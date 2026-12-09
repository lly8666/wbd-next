"""Isolated 100M downlink ordinary-inner TCP diagnosis, explicit per-source provenance."""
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
COMMON=("v4_rust_tcp/mod.rs","v4_rust_tcp/flow.rs","v4_rust_tcp/pktkit/vtcp/conn.rs","v4_rust_tcp/down_head_trace.rs")
PLATFORM={"windows":"v4_windows_rust_tcp.rs","linux":"v4_embedded_go.rs"}
PATCH="tools/m0_down_head_trace.patch"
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
        data=f"lab: down-only inner TCP metadata {role}\n".encode(),env=env).decode().strip()
    git("checkout","--detach",source)
    assert (rev("HEAD"),rev("HEAD^"),rev("HEAD^{tree}"))==(source,BASE[role],tree)
    receipt=dict(schema="M0_DOWN_HEAD_V1",platform=role,base_sha=BASE[role],fixture_sha=fixture,tree_sha=tree,source_sha=source,patch_sha256=digest,paths=files)
    (pathlib.Path(os.environ["RUNNER_TEMP"])/"inner-stall-source.json").write_text(json.dumps(receipt)+"\n",encoding="utf-8")
    export_env({"WBD_INNER_STALL_SOURCE":source,"WBD_M0_DOWN_HEAD_BUILD":"1"})
    print("WBD_DOWN_HEAD_BUILD "+json.dumps(receipt))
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
        assert r["schema"]=="M0_DOWN_HEAD_V1" and r["platform"]==role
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
    print("WBD_DOWN_HEAD_PAIR "+json.dumps(joined))
def app_locator(port):
    assert port in (54393,54394)
    return (("10.66.0.2",port),("192.0.2.2",5402))

def parse_trace(log):
    rows=[]
    for line in log.splitlines():
        m=re.search(r"\bWBD_DOWN_HEAD stage=([a-z0-9_]+)\b(.*)",line)
        if not m:continue
        stage,tail=m.groups()
        n={k:int(v) for k,v in re.findall(r"\b([a-z_]+)=(\d+)",tail)}
        raw=re.search(r"\bsacks=\[([0-9, ]*)\]",tail)
        n["sacks"]=tuple(map(int,raw[1].split(","))) if raw and raw[1].strip() else ()
        n["stage"]=stage
        rows.append(n)
    return rows

def trace_report(win,linux,receiver,port,enabled):
    """Match only positive witness rows; missing rows are not a loss verdict."""
    w,l=map(parse_trace,(win,linux))
    freq=lambda rows:{kind:sum(x["stage"]==kind for x in rows) for kind in sorted({x["stage"] for x in rows})}
    counts={"windows":freq(w),"linux":freq(l)}
    info={"counts":counts,"port":port,"first_original":"UNOBSERVED_PRE_SELECTION",
          "clock_rule":"exact metadata identity across OS; gap matched by Windows-local wall anchor; no cross-OS latency inferred"}
    if not enabled:
        assert not w and not l,"OFF arm unexpectedly emitted trace metadata"
        return {"status":"OFF_CONFIRMED",**info}
    wt=counts["windows"];lt=counts["linux"]
    wscope=[(x.get("local_port"),x.get("peer_port")) for x in w if x["stage"]=="bound"]
    lscope=[(x.get("local_port"),x.get("peer_port")) for x in l if x["stage"]=="bound"]
    both=wscope==[(port,5402)] and lscope==[(5402,port)]
    if not both or wt.get("budget_exhausted") or lt.get("budget_exhausted"):
        return {"status":"TRACE_INCOMPLETE","scope":[wscope,lscope],**info}
    start=int(receiver["window_start_unix"]*1e9)
    gaps=[g for g in receiver["rx_gap_episodes_ge_200ms"] if g["duration_s"]>=.2]
    def gap_of(row):
        t=(row["wall_ns"]-start)/1e9
        return next((g for g in gaps if g["start_s"]-.35<=t<=g["end_s"]+.35),None)
    def by(rows,stage,head=None):
        return [x for x in rows if x["stage"]==stage and (head is None or x.get("head")==head)]
    def auth(x):
        return (x.get("seq"),x.get("ack"),x.get("tsval"),x.get("tsecr"),x.get("wnd"),x["sacks"])
    def data(x):
        return (x.get("seq"),x.get("len"),x.get("tsval"),x.get("tsecr"))
    def time(x):
        return x["mono_ns"]
    advancing=lambda a,b: 0<((a-b)&0xffffffff)<0x80000000
    cases=[]
    starts=by(l,"linux_rto")+by(l,"linux_recovery")
    visited=set()
    for pick in starts:
        h=pick["head"]
        if h in visited:continue
        visited.add(h)
        held=next((x for x in by(w,"win_head_held",h) if gap_of(x) is not None),None)
        if not held:continue
        gp=gap_of(held)
        case={"head":h,"trigger":pick["stage"],"gap":gp,"positive":[],"local_explicit":[]}
        for frame in by(l,"linux_m4_data",h):
            if frame.get("ts_present")!=1 or frame["status"]!=1:continue
            dkey=data(frame)
            arrived=[x for x in by(w,"win_auth_data",h) if x.get("ts_present")==1 and data(x)==dkey]
            read=[x for x in by(w,"win_data_enqueue",h) if x.get("ts_present")==1 and data(x)==dkey]
            for drop in read:
                if drop["status"]==0 and arrived and gap_of(drop)==gp:
                    case["local_explicit"].append({"boundary":"WINDOWS_INNER_INBOX_REJECTED","data":dkey,"windows_mono_ns":time(drop)})
            if not (arrived and any(x["status"]==1 for x in read)):continue
            for owner in by(w,"win_owner_data",h):
                if (owner.get("ts_present")!=1 or data(owner)!=dkey or owner["status"]!=1
                    or not advancing(owner["after"],h) or gap_of(owner)!=gp):continue
                for ack in by(w,"win_ack_submit",h):
                    if ack.get("ts_present")!=1 or not advancing(ack["ack"],h):continue
                    aid=auth(ack)
                    if not ack["status"]:
                        case["local_explicit"].append({"boundary":"WINDOWS_ACK_NOT_IN_ACCEPTED_PREFIX","ack":aid,"windows_mono_ns":time(ack)})
                        continue
                    en=[x for x in by(l,"linux_ack_enqueue",h) if x.get("ts_present")==1 and auth(x)==aid]
                    for rejected in en:
                        if rejected["status"] in (2,3):
                            case["local_explicit"].append({"boundary":"LINUX_AUTH_ACK_QUEUE_FULL" if rejected["status"]==2 else "LINUX_AUTH_ACK_QUEUE_DISCONNECTED",
                                "ack":aid,"linux_mono_ns":time(rejected)})
                    if not any(x["status"]==1 for x in en):continue
                    veto=[x for x in by(l,"linux_owner_ack_paws_reject",h) if auth(x)==aid]
                    if veto:case["local_explicit"].append({"boundary":"LINUX_OWNER_EXPLICIT_PAWS_REJECT","ack":aid,"linux_mono_ns":time(veto[0])})
                    for proc in by(l,"linux_owner_ack",h):
                        if auth(proc)!=aid or not advancing(proc["after"],h):continue
                        case["positive"].append({"data":dkey,"ack":aid,"rcv_nxt":[owner["before"],owner["after"]],
                            "snd_una":[proc["before"],proc["after"]],"relay_credit":[proc["credit_before"],proc["credit_after"]],
                            "owner_mono_ns":{"windows":time(owner),"linux":time(proc)}})
        case["positive"]=case["positive"][:4]
        case["local_explicit"]=case["local_explicit"][:4]
        if case["positive"] or case["local_explicit"]:cases.append(case)
    status=("EXPLICIT_BOUNDARY_WITNESS" if any(c["local_explicit"] for c in cases) else
            "CORRELATED_RECOVERY_ONLY" if any(c["positive"] for c in cases) else
            "NO_ATTRIBUTION" if gaps else "NO_REPRODUCTION")
    return {"status":status,"witnesses":cases,"observed_receive_gaps":len(gaps),**info}

def paired(base,replica,order):
    base=pathlib.Path(base)
    expected=["off","on"] if replica<=2 else ["on","off"]
    assert 1<=replica<=4 and order==expected
    report={"scope":"same binary and runner; experimental probe support compiled in, OFF is not original stock bytes",
            "runner":os.environ.get("RUNNER_NAME"),"order":order,"replica":replica,"arms":{}}
    for p,arm in enumerate(order):
        path=base/arm/"client/case-0/result.json"
        row=json.loads(path.read_text(encoding="utf-8-sig"))
        assert row["stop"] and row["server"]["stop"] and row["status"]=="MEASURED_EXACT" and row["direction"]=="down"
        assert row["normal_tcp300"]["fec_mode"]=="fixed6-p2"
        field=row["down_head100"]
        assert field["port"]==54393+p and field["enabled"]==(arm=="on")
        stats={k:row["normal_tcp300"][k] for k in (
            "app_accepted_window_mbps","app_send_timeouts","window_goodput_mbps","steady_goodput_mbps","received_bytes","rx_sha256",
            "max_full_window_rx_gap_s","max_steady_window_rx_gap_s","zero_receive_seconds","gap_counts")}
        report["arms"][arm]={**stats,**field,"server_hash":row["server"]["server_identity"]["sha256"],
            "cpu":row.get("cpu100",{}),"qdisc":row["netem_observed_drop_pct"],"win_identity":row["identity"]}
    x,z=[report["arms"][k] for k in ("off","on")]
    assert x["server_hash"]==z["server_hash"] and x["win_identity"]==z["win_identity"]
    a,b=[u["window_goodput_mbps"] for u in (x,z)]
    report["same_workload_for_perturbation_check"]=all(97<=v<=103 for v in (
        a,b,x["app_accepted_window_mbps"],z["app_accepted_window_mbps"])) and abs(a-b)*100/min(a,b)<=3
    (base/"down-head100-pair.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print("WBD_DOWN_HEAD100_PAIR "+json.dumps(report),flush=True)

if __name__=="__main__":
    if sys.argv[1]=="paired":paired(sys.argv[2],int(sys.argv[3]),sys.argv[4].split(","))
    else:{"prepare":prepare,"verify":verify}[sys.argv[1]]()
