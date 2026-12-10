"""Isolated 100M downlink ordinary-inner TCP diagnosis, explicit per-source provenance."""
import hashlib
import json
import os
import pathlib
import re
import subprocess
import sys
import tarfile
import time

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
        data=f"lab: down-only inner TCP stopped ledger metadata {role}\n".encode(),env=env).decode().strip()
    git("checkout","--detach",source)
    assert (rev("HEAD"),rev("HEAD^"),rev("HEAD^{tree}"))==(source,BASE[role],tree)
    receipt=dict(schema="M0_DOWN_HEAD_LEDGER_V2",platform=role,base_sha=BASE[role],fixture_sha=fixture,tree_sha=tree,source_sha=source,patch_sha256=digest,paths=files)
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
        assert r["schema"]=="M0_DOWN_HEAD_LEDGER_V2" and r["platform"]==role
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

def wall_anchor():
    lo=time.monotonic_ns()
    wall=time.time_ns()
    hi=time.monotonic_ns()
    return [lo,wall,hi]

def guest_wall_offset(anchors):
    assert len(anchors)==2
    intervals=[]
    for w,l,d in anchors:
        wlo,ww,whi=w
        llo,lw,lhi=l
        dlo,dhi=d
        assert 0<=whi-wlo<=50_000_000 and 0<=lhi-llo<=50_000_000 and dlo<=dhi
        intervals.append([lw-lhi+dlo-(ww-wlo),lw-llo+dhi-(ww-whi)])
    low=min(i[0] for i in intervals)
    high=max(i[1] for i in intervals)
    assert 0<=high-low<=750_000_000
    return (low,high)

def trace_report(win,linux,receiver,port,enabled,anchors=()):
    """Verify the actual observable intersection; join by inner identity and local order."""
    from collections import Counter, defaultdict
    w,l=map(parse_trace,(win,linux))
    counts={"windows":dict(Counter(x["stage"] for x in w)),"linux":dict(Counter(x["stage"] for x in l))}
    info={"counts":counts,"port":port,"first_original":"UNOBSERVED_PRE_SELECTION",
          "clock_rule":"Windows and guest wall anchors bracket local control RTT, no cross-OS latency inferred"}
    if not enabled:
        assert not w and not l,"OFF arm unexpectedly emitted trace metadata"
        return {"status":"OFF_CONFIRMED",**info}
    def index(rows):
        d=defaultdict(list)
        for x in rows:
            anchor=x["stage"] in ("bound","ledger_stop")
            d[x["stage"],None if anchor else x.get("head")].append(x)
        return d
    wi,li=map(index,(w,l))
    def coverage(rows,by,local,remote):
        bound=by["bound",None]
        stop=by["ledger_stop",None]
        assert len(bound)==len(stop)==1,"missing bound/Stop receipt"
        a,b=bound[0],stop[0]
        assert (a["local_port"],a["peer_port"],a["binds"])==(local,remote,1),"wrong bound"
        count=b["retained"]
        assert count==len(rows)-2 and b["attempted"]==count and b["overflow"]==b["skipped"]==0,"event loss or ledger overflow"
        assert all(a["mono_ns"]<=x["mono_ns"]<=b["mono_ns"] for x in rows),"local observation outside scope"
        assert all(abs((x["wall_ns"]-a["wall_ns"])-(x["mono_ns"]-a["mono_ns"]))<=50_000_000
                   for x in rows),"wall clock step within observation"
        return a,b
    try:
        wb,we=coverage(w,wi,port,5402);lb,le=coverage(l,li,5402,port)
        off0,off1=guest_wall_offset(anchors)
        off0-=100_000_000;off1+=100_000_000
        start=round(receiver["window_start_unix"]*1e9)
        lo=max(10.,(wb["wall_ns"]-start)/1e9,(lb["wall_ns"]-off0-start)/1e9)
        hi=min(295.,(we["wall_ns"]-start)/1e9,(le["wall_ns"]-off1-start)/1e9)
        assert lo<=10.001 and hi>=294.999,"real complete steady observation intersection missing"
    except (AssertionError,KeyError,ValueError) as exc:
        return {"status":"TRACE_COVERAGE_INCOMPLETE","reason":str(exc),
                "observability":{"windows_stop":wi["ledger_stop",None],"linux_stop":li["ledger_stop",None]},**info}

    info.update(common_steady_window_s=[lo,hi],wall_offset_ns=[off0,off1],
                observability={"windows_stop":we,"linux_stop":le},
                ack_enqueue_stamp="begin of try_send; before field is approximate call-to-receipt microseconds")
    gaps=[g for g in receiver["rx_gap_episodes_ge_200ms"] if g["duration_s"]>=.2 and
          not g["end_censored"] and g["start_s"]>=lo and g["end_s"]<=hi]
    def gap_of(row):
        t=(row["wall_ns"]-start)/1e9
        return next((g for g in gaps if g["start_s"]-.075<=t<=g["end_s"]+.25),None)
    def lwindow(x):
        return start+int(lo*1e9)<=x["wall_ns"]-off1 and x["wall_ns"]-off0<=start+int(hi*1e9)
    def fingerprint(x,kind):
        if x.get("ts_present")!=1:return None
        fields=("seq","len","tsval","tsecr") if kind=="data" else ("seq","ack","tsval","tsecr","wnd","sacks")
        return tuple(x.get(k) for k in fields)
    def exact(by,stage,h,k,seq):
        if seq is None:return None
        r=[x for x in by[stage,h] if fingerprint(x,k)==seq]
        return r[0] if len(r)==1 else None
    ahead=lambda a,b:0<((a-b)&0xffffffff)<0x80000000
    before_or_equal=lambda a,b:0<=((b-a)&0xffffffff)<0x80000000
    local_order=lambda *x:all(a["mono_ns"]<=b["mono_ns"] for a,b in zip(x,x[1:]))
    starts=defaultdict(list)
    for x in l:
        if x["stage"] in ("linux_rto","linux_rto_repeat","linux_recovery") and lwindow(x):
            starts[x["head"]].append(x)
    matched=[h for h in starts if wi["win_head_held",h]]
    results=[]
    for h in matched:
        witnessed=[];rejected=[]
        declared=sorted(starts[h],key=lambda x:x["mono_ns"])
        for source in li["linux_m4_data",h]:
            if source["status"]!=1 or not lwindow(source) or not local_order(declared[0],source):continue
            k=fingerprint(source,"data")
            if exact(li,"linux_m4_data",h,"data",k) is not source:continue
            auth=exact(wi,"win_auth_data",h,"data",k)
            accepted=exact(wi,"win_data_enqueue",h,"data",k)
            if not auth or not accepted or not local_order(auth,accepted):continue
            gap=gap_of(accepted)
            if not accepted["status"]:
                if gap:rejected.append({"boundary":"WINDOWS_AUTH_DATA_QUEUE_REJECTED","gap":gap,"data":k,"side":"windows","mono_ns":accepted["mono_ns"]})
                continue
            owner=exact(wi,"win_owner_data",h,"data",k)
            if not owner or not owner["status"] or not local_order(accepted,owner):continue
            if not (before_or_equal(owner["before"],h) and ahead(owner["after"],h)):continue
            gap=gap_of(owner)
            if not gap:continue
            for ack in wi["win_ack_submit",h]:
                ident=fingerprint(ack,"ack")
                if ident is None or not (local_order(owner,ack) and ahead(ack["ack"],h)):continue
                if exact(wi,"win_ack_submit",h,"ack",ident) is not ack:continue
                if not ack["status"]:
                    rejected.append({"boundary":"WINDOWS_ACK_NOT_IN_ACCEPTED_PREFIX","gap":gap,"ack":ident,"side":"windows","mono_ns":ack["mono_ns"]})
                    continue
                enqueue=exact(li,"linux_ack_enqueue",h,"ack",ident)
                if not enqueue or not lwindow(enqueue) or not local_order(source,enqueue):continue
                if enqueue["status"] in (2,3):
                    rejected.append({"boundary":"LINUX_AUTH_ACK_QUEUE_REJECTED","reason":enqueue["status"],"gap":gap,"ack":ident,"side":"linux","mono_ns":enqueue["mono_ns"]})
                    continue
                paws=exact(li,"linux_owner_ack_paws_reject",h,"ack",ident)
                if paws and local_order(enqueue,paws):
                    rejected.append({"boundary":"LINUX_OWNER_ACK_PAWS_REJECT","gap":gap,"ack":ident,"side":"linux","mono_ns":paws["mono_ns"]})
                proc=exact(li,"linux_owner_ack",h,"ack",ident)
                if not proc or not proc["status"] or not lwindow(proc) or not local_order(enqueue,proc):continue
                if not (before_or_equal(proc["before"],h) and ahead(proc["after"],h)):continue
                witnessed.append({"gap":gap,"data":k,"feedback":ident,"windows_frontier":[owner["before"],owner["after"]],
                    "linux_frontier":[proc["before"],proc["after"]],"relay_credit":[proc["credit_before"],proc["credit_after"]],
                    "windows_order_ns":[auth["mono_ns"],accepted["mono_ns"],owner["mono_ns"],ack["mono_ns"]],
                    "linux_order_ns":[source["mono_ns"],enqueue["mono_ns"],proc["mono_ns"]]})
        if witnessed or rejected:
            results.append({"head":h,"rto_count":sum(x["stage"] in ("linux_rto","linux_rto_repeat") for x in declared),
                "recovery_witnesses":witnessed[:4],"boundary_witnesses":rejected[:4],
                "same_gap_recovery_and_reject":any(x["gap"]==z["gap"] and z["mono_ns"]<=x[z["side"]+"_order_ns"][-1]
                    for x in witnessed for z in rejected)})
    status=("MATCHED_BOUNDARY_AND_RECOVERY" if any(x["same_gap_recovery_and_reject"] for x in results) else
        "MATCHED_RECOVERY_ONLY" if any(x["recovery_witnesses"] for x in results) else
        "EXPLICIT_BOUNDARY_SIDE_EVIDENCE" if any(x["boundary_witnesses"] for x in results) else
        "MATCHED_HEAD_NOT_ATTRIBUTED" if matched else "NO_MATCHED_HEAD" if gaps else "NO_REPRODUCTION")
    return {"status":status,"witnesses":results[:12],"observed_steady_gaps":len(gaps),
        "linux_qualified_heads":len(starts),"windows_held_heads":sum(k[0]=="win_head_held" for k in wi),
        "shared_heads":len(matched),"shared_head_examples":matched[:12],**info}

def paired(base,replica,order):
    base=pathlib.Path(base)
    assert replica==1 and order==["off","on"]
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
    ca,cb=[r["cpu"].get("sender_accepted_steady_mbps") for r in (x,z)]
    sa,sb=[r["steady_goodput_mbps"] for r in (x,z)]
    report["same_workload_for_perturbation_check"]=all(v is not None and 97<=v<=103 for v in (
        a,b,sa,sb,ca,cb,x["app_accepted_window_mbps"],z["app_accepted_window_mbps"])) and (
        abs(a-b)*100/min(a,b)<=3 and abs(sa-sb)*100/min(sa,sb)<=3)
    (base/"down-head100-pair.json").write_text(json.dumps(report,indent=2)+"\n",encoding="utf-8")
    print("WBD_DOWN_HEAD100_PAIR "+json.dumps(report),flush=True)

if __name__=="__main__":
    if sys.argv[1]=="paired":paired(sys.argv[2],int(sys.argv[3]),sys.argv[4].split(","))
    else:{"prepare":prepare,"verify":verify}[sys.argv[1]]()
