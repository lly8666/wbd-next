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
    "windows":("crates/wbd-engine/src/v4_windows_native_runtime.rs","crates/wbd-engine/src/v4_windows_rust_tcp.rs",
               "crates/wbd-engine/src/v4_windows_fec2_owner.rs","crates/wbd-engine/src/v4_fec2_live_rx.rs","crates/wbd-engine/src/v4_owner_crypto.rs"),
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
def auth_rows(log,role,host,with_fec=False):
    pattern=re.compile(r"WBD_ROUTE4_EVT role=([a-z]+) seq=(\d+) len=(\d+) inner_seq=(\d+) inner_len=(\d+) pn=(\d+) outcome=(\d+)")
    stop_pat=re.compile(r"WBD_ROUTE4_STOP role=([a-z]+) host=([.0-9]+) retained=(\d+) overflow=(\d+) invalid=(\d+) unresolved=(\d+)(?: fec_recovered=(\d+) fec_decoder_rejects=(\d+))?")
    events=[];stops=[]
    for line in log.splitlines():
        if line.startswith("WBD_ROUTE4_EVT "):
            m=pattern.fullmatch(line);assert m and m[1]==role,line
            wire_seq,wire_len,inner_seq,inner_len,pn,outcome=map(int,m.groups()[1:])
            assert wire_len>0 and outcome in (1,2,3,4,5,6,7,8) and (role!="linux" or (outcome==1 and inner_len>0))
            events.append(((wire_seq,wire_len),(inner_seq,inner_len),pn,outcome))
        elif line.startswith("WBD_ROUTE4_STOP "):
            m=stop_pat.fullmatch(line);assert m and (m[1],m[2])==(role,host),line
            stops.append(tuple(int(x or 0) for x in m.groups()[2:]))
    assert len(stops)==1 and stops[0][:4]==(len(events),0,0,0) and events,"incomplete endpoint observation"
    if with_fec:return events,{"recovered_frame_outputs":stops[0][4],"decoder_rejects":stops[0][5]}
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

def fixed_report(win,linux,leaf,keys,ambiguity,pressure_records=None):
    from collections import Counter,defaultdict
    assert leaf["status"]=="ROUTE_TWO_TAP_POSITIVE" and leaf["sockets_closed"] and leaf["pkttypes"]==[0,4]
    assert leaf["unmatched"]==leaf["order_or_ttl"]==0 and leaf["tuple"][:2]==["10.248.82.2",443] and leaf["tuple"][3]==41031
    actual={tuple(x) for x in keys}
    ambiguous={tuple(k):tuple(n) for k,n in ambiguity}
    assert len(actual)==len(keys)==leaf["matched"]
    assert len(ambiguous)==len(ambiguity)==leaf["ambiguous"] and not actual.intersection(ambiguous)
    assert all(min(n)>=1 and max(n)>1 for n in ambiguous.values())
    assert len(actual)+len(ambiguous)==leaf["eligible"]
    host=leaf["tuple"][2]
    tables={};stats={}
    for role,log in (("linux",linux),("windows",win)):
        rows,stats[role]=auth_rows(log,role,host,with_fec=True) if pressure_records is None else pressure_records[role]
        t=defaultdict(list)
        for k,inner,pn,kind in rows:t[k].append((inner,pn,kind))
        tables[role]=t
    ll,ww=tables["linux"],tables["windows"]
    original=lambda v:v[0][1]>0 and v[2]==1
    lt={k for k,vs in ll.items() if any(original(x) for x in vs)}
    wt={k for k,vs in ww.items() if any(original(x) for x in vs)}
    target=(lt|wt)&actual
    outside=(lt|wt)-(actual|set(ambiguous))
    bounded_ambiguous=(lt|wt)&set(ambiguous)
    result=Counter();matched_source=defaultdict(set)
    for k in target:
        a,b=ll.get(k,[]),ww.get(k,[])
        if len(a)>1 or len(b)>1:result["endpoint_ambiguous"]+=1
        elif not a or not b:result["missing_endpoint"]+=1
        elif not original(b[0]):result["not_original_source_auth"]+=1
        elif a[0][1]!=b[0][1]:result["mismatched_pn"]+=1
        elif a[0][0]!=b[0][0]:result["inner_identity_mismatch"]+=1
        else:
            result["exact"]+=1;matched_source[a[0][0]].add((k,a[0][1]))
    wc=Counter(v[2] for vs in ww.values() for v in vs)
    qualified=result["exact"]>=64 and result["exact"]==len(target) and not outside and wc[6]>0
    return {"status":"ROUTE4_FIXED_POSITIVE" if qualified else "ROUTE4_FIXED_INCOMPLETE",
        "scope":"GE0 Fixed6/P2, exact published original source PN versus original authenticated Win source; positive unique cohort only",
        "router_qualified_keys":len(actual),"router_ambiguous_keys":len(ambiguous),"target_ambiguous_excluded":len(bounded_ambiguous),
        "router_duplicate_multiplicity":[list(n) for n in ambiguous.values()],
        "eligible_known_target":len(target),"same_flow_same_pn_four_point":result["exact"],
        "unmapped_router_keys":len(actual-target),"target_outside_router_window_or_unmatched":len(outside),
        "endpoint_ambiguous":result["endpoint_ambiguous"],"missing_endpoint":result["missing_endpoint"],
        "not_original_source_auth":result["not_original_source_auth"],"mismatched_pn":result["mismatched_pn"],
        "inner_identity_mismatch":result["inner_identity_mismatch"],
        "linux_target_published_xsk":sum(len(ll[k]) for k in lt),"win_actual_original_target_source_auth":sum(original(x) for k in wt for x in ww[k]),
        "win_authenticated_parity":wc[6],"win_preparse_reject":wc[3],"win_no_origin_auth_proof":wc[8],"win_invalid_authenticated_source_shape":wc[7],
        "win_decoder_outputs":stats["windows"],"same_inner_multiple_distinct_record_pn":sum(len(v)>1 for v in matched_source.values()),
        "same_key_outer_reappearance":"ambiguity and multiplicity only; no retransmit or negative attribution inferred"}

def pressure_report(win_log,linux_log,leaf,router,win,linux):
    import struct
    assert leaf["pcap_deleted"] and leaf["clock_consistent"] and leaf["positive_common_s"]>=10
    assert all(x==y and z==0 and x<(1<<19) for x,y,z in leaf["pcap_stats"])
    a=router.read_bytes();assert a[:4]==b"RTF1" and len(a)<=4+20*(1<<19)
    keys=[];amb=[]
    for s,n,x,y,d in struct.iter_unpack("<IIIII",a[4:]):
        assert d in (0,1)
        if d:amb.append(((s,n),(x,y)))
        else:
            assert (x,y)==(1,1)
            keys.append((s,n))
    rows={}
    for role,log,p in (("windows",win_log,win),("linux",linux_log,linux)):
        raw=p.read_bytes();n=int.from_bytes(raw[4:8],"little")
        assert raw[:4]==b"R4P1" and len(raw)==8+24*n and 0<n<(1<<19)
        expect=f"WBD_ROUTE4_NATIVE_STORE role={role} rows={n} limit=524288 row_width=24"
        assert log.splitlines().count(expect)==1
        hdr=rf"^WBD_ROUTE4_STOP role={role} host={re.escape(leaf['tuple'][2])} retained={n} overflow=0 invalid=0 unresolved=0 fec_recovered=(\d+) fec_decoder_rejects=(\d+)$"
        [stop]=re.findall(hdr,log,re.M)
        obs=[((s,w),(z,u),pn,d) for pn,s,z,w,u,d in struct.iter_unpack("<QIIHHB3x",raw[8:])]
        assert all(w>0 and d in (1,2,3,4,5,6,7,8) and (role!="linux" or (u>0 and d==1)) for (_,w),(_,u),_,d in obs)
        rows[role]=obs,{"recovered_frame_outputs":int(stop[0]),"decoder_rejects":int(stop[1])}
    return fixed_report(win_log,linux_log,leaf,keys,amb,rows)

if __name__=="__main__":
    {"prepare":prepare,"verify":verify}[sys.argv[1]]()
