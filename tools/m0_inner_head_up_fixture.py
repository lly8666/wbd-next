"""Build and verify separate CI-only observations from the exact prior UP endpoints."""
import hashlib
import json
import os
import pathlib
import re
import subprocess
import sys
import tarfile

BASE={"windows":"234bd76f29a7a5b71fef4b319bcf85067b9ac464","linux":"40984f4e7817dea685754cd7d50b6f23fe27f1b8"}
ROOT="crates/wbd-engine/src/"
COMMON=("v4_rust_tcp/mod.rs","v4_rust_tcp/flow.rs","v4_rust_tcp/pktkit/vtcp/conn.rs","v4_rust_tcp/up_head_trace.rs")
PLATFORM={"windows":"v4_windows_rust_tcp.rs","linux":"v4_embedded_go.rs"}
PATCH="tools/m0_inner_head_up_trace.patch"
CLIENT=("10.66.0.2",54393)
ORIGIN=("192.0.2.2",5402)
def git(*a,data=None,env=None):
    return subprocess.run(["git","-c","core.autocrlf=false",*a],check=True,input=data,env=env,stdout=subprocess.PIPE).stdout
def rev(x):return git("rev-parse",x).decode().strip()
def unlocks(fixture):
    assert os.environ["GITHUB_ACTIONS"]=="true"
    assert re.fullmatch("[0-9a-f]{40}",fixture)
    raw=git("show",fixture+":"+PATCH)
    return raw,hashlib.sha256(raw).hexdigest()
def export_env(values):
    with open(os.environ["GITHUB_ENV"],"a",encoding="utf-8",newline="\n") as f:
        for k,v in values.items():f.write(f"{k}={v}\n")
def prepare():
    fixture=os.environ["GITHUB_SHA"]
    role="windows" if sys.platform=="win32" else "linux" if sys.platform=="linux" else None
    assert role and rev("HEAD")==fixture
    raw,digest=unlocks(fixture)
    files=sorted(ROOT+s for s in (*COMMON,PLATFORM[role]))
    args=["--index",*["--include="+p for p in files],"-"]
    git("checkout","--detach",BASE[role])
    git("apply","--check",*args,data=raw);git("apply",*args,data=raw)
    assert sorted(git("diff","--cached","--name-only").decode().splitlines())==files
    tree=git("write-tree").decode().strip()
    env=os.environ.copy()
    for key in ("AUTHOR","COMMITTER"):
        env.update({f"GIT_{key}_NAME":"M0 CI",f"GIT_{key}_EMAIL":"m0-ci@example.invalid",f"GIT_{key}_DATE":"1735689600 +0000"})
    source=git("-c","commit.gpgSign=false","commit-tree",tree,"-p",BASE[role],"-F","-",
        data=f"lab: UP-only inner TCP metadata {role}\n".encode(),env=env).decode().strip()
    git("checkout","--detach",source)
    assert (rev("HEAD"),rev("HEAD^"),rev("HEAD^{tree}"))==(source,BASE[role],tree)
    receipt=dict(schema="M0_UP_HEAD_V1",platform=role,base_sha=BASE[role],fixture_sha=fixture,tree_sha=tree,source_sha=source,patch_sha256=digest,paths=files)
    (pathlib.Path(os.environ["RUNNER_TEMP"])/"inner-stall-source.json").write_text(json.dumps(receipt)+"\n",encoding="utf-8")
    export_env({"WBD_INNER_STALL_SOURCE":source})
    print("WBD_UP_HEAD_BUILD "+json.dumps(receipt))
def verify():
    fixture=os.environ["GITHUB_SHA"]
    _,digest=unlocks(fixture)
    with tarfile.open("linux-quality-candidate/bundle.tar","r:") as f:
        def j(name):
            members=[x for x in f.getmembers() if x.name.removeprefix("./")==name]
            assert len(members)==1 and members[0].isfile()
            return json.load(f.extractfile(members[0]))
        l=j("inner-stall-source.json");manifest=j("manifest.json")
    d=pathlib.Path("current-ab")
    w=json.loads((d/"inner-stall-source.json").read_text(encoding="utf-8"))
    dll=json.loads((d/"current-dll-manifest.json").read_text(encoding="utf-8-sig"))
    go=json.loads((d/"timer-go-manifest.json").read_text(encoding="utf-8-sig"))
    for role,r in (("windows",w),("linux",l)):
        assert r["schema"]=="M0_UP_HEAD_V1" and r["platform"]==role
        assert r["base_sha"]==BASE[role] and r["fixture_sha"]==fixture and r["patch_sha256"]==digest
        assert all(re.fullmatch("[0-9a-f]{40}",r[k]) for k in ("source_sha","tree_sha"))
        assert r["source_sha"]!=r["base_sha"]
        assert r["paths"]==sorted(ROOT+s for s in (*COMMON,PLATFORM[role]))
    assert w["source_sha"]==dll["source_sha"]==go["source_sha"]
    assert l["source_sha"]==manifest["source_sha"] and manifest["architecture"]=="x86_64"
    joined={"windows":w,"linux":l,"note":"same frozen bases; separate diagnostic binaries, not baseline hashes"}
    p=pathlib.Path("h2442-out");p.mkdir(exist_ok=True)
    (p/"inner-stall-build-identity.json").write_text(json.dumps(joined)+"\n",encoding="utf-8")
    export_env({"EXPECTED_LINUX_SHA":l["source_sha"],"EXPECTED_PRODUCT_SHA":w["source_sha"],"FROZEN_WIN_RUN":os.environ["GITHUB_RUN_ID"]})
    print("WBD_UP_HEAD_PAIR "+json.dumps(joined))
def trace_report(win,linux,receiver):
    """Return observed scope only; no absence is an attribution."""
    rx_ns=round(receiver["window_start_unix"]*1e9)
    gaplist=[g for g in receiver["rx_gap_episodes_ge_200ms"] if g["duration_s"]>=1]
    def parse(log):
        out=[]
        for line in log.splitlines():
            a=re.search(r"(?:^|\s)WBD_UP_HEAD stage=([a-z_]+)\b(.*)",line)
            if not a:continue
            stage,tail=a.groups()
            d={k:int(v) for k,v in re.findall(r"\b(head|seq|ack|len|accepted|rcv_nxt|before_una|after_una|wall_ns)=(\d+)",tail)}
            ts=re.search(r"\bts=Some\(\((\d+), (\d+)\)\)",tail)
            if ts:d["ts"]=tuple(map(int,ts.groups()))
            d["stage"]=stage;out.append(d)
        return out
    w,l=parse(win),parse(linux)
    def by(rows,stage):return [q for q in rows if q["stage"]==stage]
    available=bool(by(w,"bound") and by(l,"bound"))
    budget=bool(by(w,"budget_exhausted") or by(l,"budget_exhausted"))
    after=lambda x,y:0<(x-y)&0xffffffff<0x80000000
    gap=lambda q:next((i for i,g in enumerate(gaplist) if g["start_s"]-0.4<=(q.get("wall_ns",0)-rx_ns)/1e9<=g["end_s"]+0.4),None)
    def identity(q,fields):return tuple(q.get(k) for k in fields) if all(k in q for k in fields) else None
    dkey=("head","seq","len","ts");akey=("head","seq","ack","ts")
    out=[];explicit=[]
    for f in by(w,"win_data_submit"):
        if gap(f) is None:continue
        if f.get("accepted")==0:explicit.append({"boundary":"WINDOWS_SUBMIT_NOT_ACCEPTED","head":f["head"],"clock_ns":f["wall_ns"]})
        if f.get("accepted")!=1 or identity(f,dkey) is None:continue
        en=[x for x in by(l,"linux_data_enqueue") if identity(x,dkey)==identity(f,dkey)]
        if not en:continue
        if any(x.get("accepted")==0 for x in en):explicit.append({"boundary":"LINUX_AUTHENTICATED_ENQUEUE_REJECTED","head":f["head"],"clock_ns":en[0]["wall_ns"]})
        if not any(x.get("accepted")==1 for x in en):continue
        if not any(identity(x,dkey)==identity(f,dkey) for x in by(l,"linux_owner_data")):continue
        for a in by(l,"linux_advance"):
            if a.get("head")!=f["head"] or not after(a.get("rcv_nxt",0),f["head"]):continue
            for k in by(l,"linux_ack_submit"):
                if (k.get("head"),k.get("ack"),k.get("accepted"))!=(f["head"],a["rcv_nxt"],1) or identity(k,akey) is None:continue
                if not any(identity(x,akey)==identity(k,akey) and x.get("accepted")==1 for x in by(w,"win_ack_enqueue")):continue
                if not any(identity(x,akey)==identity(k,akey) and after(x.get("after_una",0),f["head"]) for x in by(w,"win_owner_ack")):continue
                out.append({"head":f["head"],"data":identity(f,dkey),"feedback":identity(k,akey),"gap":gaplist[gap(f)]})
    return {"status":"TRACE_INCOMPLETE" if not available or budget else "CORRELATED_RECOVERY" if out else "EXPLICIT_QUEUE_OR_SUBMIT_EVIDENCE" if explicit else "NO_ATTRIBUTION" if gaplist else "NO_REPRODUCTION",
        "ge1s_gaps":len(gaplist),"trace_counts":{"windows":len(w),"linux":len(l)},"both_bound":available,"budget_exhausted":budget,
        "positive_chain_examples":out[:4],"explicit_not_accepted":explicit[:4],
        "note":"post-return/stamped boundaries; exact same header metadata; outer wire not inferred from absence"}
if __name__=="__main__":
    {"prepare":prepare,"verify":verify}[sys.argv[1]]()
