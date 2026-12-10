"""Frozen source and four-station metadata receipt for one isolated GE0 test."""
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
COMMON=("crates/wbd-engine/src/v4_rust_tcp/mod.rs","crates/wbd-engine/src/v4_rust_tcp/route4.rs")
PLATFORM={
    "windows":("crates/wbd-engine/src/v4_windows_native_runtime.rs","crates/wbd-engine/src/v4_windows_rust_tcp.rs"),
    "linux":("crates/wbd-engine/src/v4_embedded_go.rs","crates/wbd-platform/src/linux_raw_carrier.rs"),
}
PATCH="tools/m0_route4_trace.patch"
def allowed(role):return sorted((*COMMON,*PLATFORM[role]))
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
    files=allowed(role)
    args=["--index",*["--include="+p for p in files],"-"]
    git("checkout","--detach",BASE[role])
    git("apply","--check",*args,data=raw);git("apply",*args,data=raw)
    assert sorted(git("diff","--cached","--name-only").decode().splitlines())==files
    tree=git("write-tree").decode().strip()
    env=os.environ.copy()
    for key in ("AUTHOR","COMMITTER"):
        env.update({f"GIT_{key}_NAME":"M0 CI",f"GIT_{key}_EMAIL":"m0-ci@example.invalid",f"GIT_{key}_DATE":"1735689600 +0000"})
    source=git("-c","commit.gpgSign=false","commit-tree",tree,"-p",BASE[role],"-F","-",
        data=f"lab: route4 opt-in stopped metadata {role}\n".encode(),env=env).decode().strip()
    git("checkout","--detach",source)
    assert (rev("HEAD"),rev("HEAD^"),rev("HEAD^{tree}"))==(source,BASE[role],tree)
    receipt=dict(schema="M0_ROUTE4_LEDGER_V1",platform=role,base_sha=BASE[role],fixture_sha=fixture,tree_sha=tree,source_sha=source,patch_sha256=digest,paths=files)
    (pathlib.Path(os.environ["RUNNER_TEMP"])/"inner-stall-source.json").write_text(json.dumps(receipt)+"\n",encoding="utf-8")
    export_env({"WBD_INNER_STALL_SOURCE":source,"WBD_M0_ROUTE4_BUILD":"1"})
    print("WBD_ROUTE4_BUILD "+json.dumps(receipt))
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
        assert r["schema"]=="M0_ROUTE4_LEDGER_V1" and r["platform"]==role
        assert r["base_sha"]==BASE[role] and r["fixture_sha"]==fixture and r["patch_sha256"]==digest
        assert all(re.fullmatch("[0-9a-f]{40}",r[k]) for k in ("source_sha","tree_sha"))
        assert r["source_sha"]!=r["base_sha"]
        assert r["paths"]==allowed(role)
    assert w["source_sha"]==dll["source_sha"]==go["source_sha"]
    assert l["source_sha"]==manifest["source_sha"] and manifest["architecture"]=="x86_64"
    joined={"windows":w,"linux":l,"note":"same frozen bases; separate diagnostic binaries, not baseline hashes"}
    p=pathlib.Path("h2442-out");p.mkdir(exist_ok=True)
    (p/"inner-stall-build-identity.json").write_text(json.dumps(joined)+"\n",encoding="utf-8")
    export_env({"EXPECTED_LINUX_SHA":l["source_sha"],"EXPECTED_PRODUCT_SHA":w["source_sha"],"FROZEN_WIN_RUN":os.environ["GITHUB_RUN_ID"]})
    print("WBD_ROUTE4_PAIR "+json.dumps(joined))
def auth_rows(log,role,host):
    pattern=re.compile(r"WBD_ROUTE4_EVT role=([a-z]+) seq=(\d+) len=(\d+) inner_seq=(\d+) inner_len=(\d+) pn=(\d+) outcome=(\d+)")
    stop_pat=re.compile(r"WBD_ROUTE4_STOP role=([a-z]+) host=([.0-9]+) retained=(\d+) overflow=(\d+) invalid=(\d+) unresolved=(\d+)")
    events=[];stops=[]
    for line in log.splitlines():
        if line.startswith("WBD_ROUTE4_EVT "):
            m=pattern.fullmatch(line);assert m and m[1]==role,line
            wire_seq,wire_len,inner_seq,inner_len,pn,outcome=map(int,m.groups()[1:])
            assert wire_len>0 and outcome in (1,2,3,4,5) and (role!="linux" or (outcome==1 and inner_len>0))
            events.append(((wire_seq,wire_len),(inner_seq,inner_len),pn,outcome))
        elif line.startswith("WBD_ROUTE4_STOP "):
            m=stop_pat.fullmatch(line);assert m and (m[1],m[2])==(role,host),line
            stops.append(tuple(map(int,m.groups()[2:])))
    assert stops==[(len(events),0,0,0)] and events,"incomplete endpoint observation"
    return events

def report(win,linux,leaf,keys):
    from collections import Counter,defaultdict
    assert leaf["status"]=="ROUTE_TWO_TAP_EXACT" and leaf["sockets_closed"] and leaf["pkttypes"]==[0,4]
    assert leaf["tuple"][:2]==["10.248.82.2",443] and leaf["tuple"][3]==41031
    actual={tuple(map(int,x)) for x in keys}
    assert len(actual)==len(keys)==leaf["matched"] and actual
    host=leaf["tuple"][2]
    out={};all_rows={}
    for role,log in (("windows",win),("linux",linux)):
        rows=auth_rows(log,role,host);table=defaultdict(list)
        for k,inner,pn,outcome in rows:table[k].append((inner,pn,outcome))
        out[role]=table;all_rows[role]=rows
    is_target=lambda xs:any(i[1]>0 and status==1 for i,_,status in xs)
    targets={k for k in actual if is_target(out["linux"].get(k,[])) or is_target(out["windows"].get(k,[]))}
    count=Counter()
    for k in targets:
        ls,ws=out["linux"].get(k,[]),out["windows"].get(k,[])
        if len(ls)>1 or len(ws)>1:count["ambiguous"]+=1
        elif not ls or not ws:count["boundaries_unmatched"]+=1
        elif ws[0][2]!=1 or not ws[0][0][1]:count["not_original_auth_data"]+=1
        elif ls[0][0]!=ws[0][0]:count["inner_identity_mismatch"]+=1
        else:count["exact"]+=1
    win_counts=Counter(status for _,_,_,status in all_rows["windows"])
    return {"status":"ROUTE4_EXACT" if count["exact"]>=64 and count["exact"]==len(targets) else "ROUTE4_INCOMPLETE",
        "scope":"published XSK prefix and WinXDP original DATA auth: positive joined inner TCP records only",
        "observer_kernel":leaf["kernel"],"tap_keys":len(actual),"known_inner_keys":len(targets),
        "not_identified_as_inner_data":len(actual-targets),"same_flow_four_point":count["exact"],
        "ambiguous":count["ambiguous"],"boundaries_unmatched":count["boundaries_unmatched"],
        "not_original_auth_data":count["not_original_auth_data"],"inner_identity_mismatch":count["inner_identity_mismatch"],
        "linux_actual_xsk_inner_meta":len(all_rows["linux"]),"windows_pre_auth_meta":len(all_rows["windows"]),
        "windows_original_auth_data":win_counts[1],"windows_control":win_counts[2],"windows_parse_reject":win_counts[3],
        "windows_open_reject":win_counts[4],"windows_fatal_or_other":win_counts[5],
        "linux_target_outside_tap_positive_keys":sum(k not in actual for k,_,_,_ in all_rows["linux"]),
        "win_auth_target_outside_tap_positive_keys":sum(k not in actual and inner[1]>0 and status==1 for k,inner,_,status in all_rows["windows"]),
        "outside_or_unmapped":"not attributed; no inferred loss"}

if __name__=="__main__":
    {"prepare":prepare,"verify":verify}[sys.argv[1]]()
