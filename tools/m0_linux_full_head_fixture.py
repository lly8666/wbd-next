"""One scoped Linux-only build & real Full/frontier readback for Normal Off TCP300."""
import hashlib,json,os,pathlib,re,subprocess,sys,tarfile
BASE="40984f4e7817dea685754cd7d50b6f23fe27f1b8"
PATCH="tools/m0_linux_full_head_trace.patch"
CLIENT=("10.66.0.2",54393)
ORIGIN=("192.0.2.2",5402)
FILES=sorted("crates/wbd-engine/src/"+x for x in ("v4_embedded_go.rs","v4_rust_tcp/flow.rs","v4_rust_tcp/mod.rs","v4_rust_tcp/pktkit/vtcp/conn.rs","v4_rust_tcp/linux_head_full.rs"))
def git(*a,data=None,env=None):
    return subprocess.run(["git","-c","core.autocrlf=false",*a],check=True,input=data,env=env,stdout=subprocess.PIPE).stdout
def rev(x):return git("rev-parse",x).decode().strip()
def manifest():
    fixture=os.environ["GITHUB_SHA"]
    assert os.environ["GITHUB_ACTIONS"]=="true" and rev("HEAD")==fixture
    patch=git("show",fixture+":"+PATCH)
    return fixture,patch,hashlib.sha256(patch).hexdigest()
def env(k,v):
    with open(os.environ["GITHUB_ENV"],"a",encoding="utf-8",newline="\n") as f:f.write(f"{k}={v}\n")
def prepare():
    assert sys.platform=="linux"
    fixture,p,digest=manifest()
    git("checkout","--detach",BASE)
    git("apply","--check","--index","-",data=p);git("apply","--index","-",data=p)
    assert sorted(git("diff","--cached","--name-only").decode().splitlines())==FILES
    tree=git("write-tree").decode().strip()
    g=os.environ.copy()
    for k in ("AUTHOR","COMMITTER"):
        g.update({f"GIT_{k}_NAME":"M0 CI",f"GIT_{k}_EMAIL":"m0-ci@example.invalid",f"GIT_{k}_DATE":"1735689600 +0000"})
    source=git("-c","commit.gpgSign=false","commit-tree",tree,"-p",BASE,"-F","-",
        data=b"lab: Linux Full exact inner data head witness\n",env=g).decode().strip()
    git("checkout","--detach",source)
    assert (rev("HEAD"),rev("HEAD^"),rev("HEAD^{tree}"))==(source,BASE,tree)
    r=dict(schema="M0_LINUX_FULL_HEAD_1",base_sha=BASE,fixture_sha=fixture,source_sha=source,tree_sha=tree,patch_sha256=digest,paths=FILES)
    (pathlib.Path(os.environ["RUNNER_TEMP"])/"inner-stall-source.json").write_text(json.dumps(r)+"\n",encoding="utf-8")
    env("WBD_INNER_STALL_SOURCE",source)
    print("WBD_LINUX_FULL_BUILD "+json.dumps(r))
def verify():
    fixture,_,digest=manifest()
    with tarfile.open("linux-quality-candidate/bundle.tar","r:") as f:
        def read(name):
            [file]=[m for m in f.getmembers() if m.name.removeprefix("./")==name and m.isfile()]
            return json.load(f.extractfile(file))
        l=read("inner-stall-source.json");manifest_tag=read("manifest.json")
    assert l["schema"]=="M0_LINUX_FULL_HEAD_1" and l["base_sha"]==BASE and l["fixture_sha"]==fixture and l["patch_sha256"]==digest and l["paths"]==FILES
    assert all(re.fullmatch("[0-9a-f]{40}",l[k]) for k in ("source_sha","tree_sha"))
    assert l["source_sha"]!=BASE and l["source_sha"]==manifest_tag["source_sha"] and manifest_tag["architecture"]=="x86_64"
    p=pathlib.Path("h2442-out");p.mkdir(exist_ok=True)
    (p/"linux-full-head-build.json").write_text(json.dumps(l)+"\n",encoding="utf-8")
    env("EXPECTED_LINUX_SHA",l["source_sha"])
    print("WBD_LINUX_FULL_SOURCE "+json.dumps(l))
def report(linux,rx):
    stages={}
    for line in linux.splitlines():
        m=re.search(r"\bWBD_LINUX_FULL_HEAD stage=([a-z_]+)\b(.*)",line)
        if m:
            a,b=m.groups()
            stages.setdefault(a,[]).append({k:int(v) for k,v in re.findall(r"\b(\w+)=(-?\d+)",b)})
    stock=re.findall(r"\bWBD_M0_TCP_INGRESS offered=(\d+) full=(\d+) disconnected=(\d+)",linux)
    bound=stages.get("bound",[]);end=stages.get("rx_stop",[])
    if len(end)!=1 or len(bound)!=1 or len(stock)!=1:return {"status":"COVERAGE_INCOMPLETE","observed_stages":sorted(stages),"stock_receipts":len(stock)}
    [q]=end;[b]=bound;offer,full,disconnected=map(int,stock[0])
    ok=(q["full"]==full==q["other"]+q["not_data"]+q["flow_data"] and
        q["flow_data"]==q["unstable"]+q["unbound"]+q["stale"]+q["stable"] and
        q["stable"]==q["head"]+q["later"]+q["earlier"] and q["generation"]==b["generation"] and disconnected==0)
    hits=stages.get("actual_reject",[]);done=stages.get("owner_advanced",[])
    if not ok or len(hits)>1 or len(done)>1 or bool(hits)!=bool(q["head"]):
        return {"status":"COVERAGE_INCOMPLETE","stock_full":full,"coverage":q,"observed_stages":sorted(stages)}
    obs={"status":"NO_FULL_IN_RUN" if not full else "NO_STABLE_HEAD_HIT","stock_offered":offer,"coverage":q,
         "note":"owner/wake fields are observed code points, not scheduler runnable or wire-arrival times"}
    if hits:
        [hit]=hits
        rx0=round(rx["window_start_unix"]*1e9)
        hit["relative_linux_rx_s"]=(hit["wall_ns"]-rx0)/1e9
        hit["observed_phase_label"]={1:"owner_loop",2:"actual_middle_dequeue",3:"entered_existing_service_wait"}.get(hit["observed_phase"],"unobserved")
        if hit["generation"]!=q["generation"]:obs["status"]="COVERAGE_INCOMPLETE"
        elif not 0<=hit["relative_linux_rx_s"]<=300:obs["status"]="FIRST_HIT_OUTSIDE_BUSINESS"
        else:obs["status"]="EXACT_HEAD_FULL_REJECTION"
        hit["aligned_recv_gaps"]=[g for g in rx["rx_gap_episodes_ge_200ms"] if g["start_s"]<=hit["relative_linux_rx_s"]<=g["end_s"]]
        obs["first"]=hit
        if done:
            [d]=done;d["relative_linux_rx_s"]=(d["wall_ns"]-rx0)/1e9
            same=d["generation"]==hit["generation"] and d["head"]==hit["head"] and 0<((d["new_nxt"]-hit["head"])&0xffffffff)<0x80000000
            if same and obs["status"]=="EXACT_HEAD_FULL_REJECTION":obs["status"]="EXACT_HEAD_REJECTED_AND_OWNER_ADVANCED"
            elif not same:obs["status"]="COVERAGE_INCOMPLETE"
            obs["owner_advance"]=d
    return obs
if __name__=="__main__":{"prepare":prepare,"verify":verify}[sys.argv[1]]()
