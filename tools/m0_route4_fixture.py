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
def is_witness(fixture):
    return b"[m0-ge20-rto80]" in git("show","-s","--format=%B",fixture)
def postauth(fixture):
    return b"[m0-ge20-postauth]" in git("show","-s","--format=%B",fixture)
def held_head(fixture):
    return b"[m0-ge20-held-head]" in git("show","-s","--format=%B",fixture)
def held_multi(fixture):
    return b"[m0-ge20-held180]" in git("show","-s","--format=%B",fixture)
HELD_MULTI_LINUX_FIXTURE="dcb21bff445591f58e45ebce892795c9b9d65a44"
HELD_MULTI_WIN_TREE="c62fc3befcf67f0334ac691316ced5a0a27efb1b"
HELD_EXTRA_LINUX=("crates/wbd-engine/src/v4_rust_tcp/flow.rs","crates/wbd-engine/src/v4_rust_tcp/linux_owner.rs")
HELD_EXTRA_WINDOWS=("crates/wbd-engine/src/v4_rust_tcp/client_owner.rs","crates/wbd-engine/src/v4_rust_tcp/flow.rs")
HELD_TREE={
    "linux":"cf218b40e2c5f6ad390e070dfe51611a3787a40c",
    "windows":"28c700d0dff48eb5f00c3ff59b03b5c001f9d5be",
}
def allowed(role,witness=False,post=False,held=False):
    conn=("crates/wbd-engine/src/v4_rust_tcp/pktkit/vtcp/conn.rs",) if (witness and role=="linux") or (post and role=="windows") else ()
    extra=(HELD_EXTRA_LINUX if role=="linux" else HELD_EXTRA_WINDOWS) if held else ()
    return sorted((*COMMON,*PLATFORM[role],*conn,*extra))
def git(*a,data=None,env=None):
    return subprocess.run(["git","-c","core.autocrlf=false",*a],check=True,input=data,env=env,stdout=subprocess.PIPE).stdout
def rev(x):return git("rev-parse",x).decode().strip()
def unlocks(fixture):
    assert os.environ["GITHUB_ACTIONS"]=="true"
    assert re.fullmatch("[0-9a-f]{40}",fixture)
    msg=git("show","-s","--format=%B",fixture)
    patch="tools/m0_route4_witness180.patch" if b"[m0-ge20-rto180-five]" in msg or b"[m0-ge20-postauth]" in msg or b"[m0-ge20-held-head]" in msg else "tools/m0_route4_witness80.patch" if b"[m0-ge20-rto80]" in msg else PATCH
    raw=git("show",fixture+":"+patch)
    return raw,hashlib.sha256(raw).hexdigest()
def post_patch(fixture):
    return git("show",fixture+":tools/m0_route4_postauth.patch")
def held_layers(fixture,role):
    paths=("tools/m0_route4_rto_sparse.patch",) if role=="linux" else (
        "tools/m0_route4_postauth.patch","tools/m0_route4_w1q_readiness.patch","tools/m0_route4_w1q_head_runtime.patch")
    if role=="windows" and held_multi(fixture):paths+=("tools/m0_route4_w1q_head_multi.patch",)
    return [git("show",fixture+":"+p) for p in paths]
def held_tree(role,fixture):
    return HELD_MULTI_WIN_TREE if role=="windows" and held_multi(fixture) else HELD_TREE[role]
def held_digest(raw,fixture,role):
    return hashlib.sha256(raw+b"".join(held_layers(fixture,role))).hexdigest()
def apply_held(layer,files):
    # Each incremental slice has an exact OS-specific source allowlist.
    actual={l.split("\t")[-1] for l in git("apply","--numstat","-",data=layer).decode().splitlines()}
    assert actual and actual<=set(files)
    git("apply","--check","--index","-",data=layer);git("apply","--index","-",data=layer)
def export_env(values):
    with open(os.environ["GITHUB_ENV"],"a",encoding="utf-8",newline="\n") as f:
        for k,v in values.items():f.write(f"{k}={v}\n")
def prepare():
    fixture=os.environ["GITHUB_SHA"]
    role="windows" if sys.platform=="win32" else "linux" if sys.platform=="linux" else None
    assert role and rev("HEAD")==fixture
    raw,digest=unlocks(fixture)
    base_files=allowed(role,is_witness(fixture))
    post=postauth(fixture)
    held=held_head(fixture)
    assert not post or role=="windows"
    assert not held or (is_witness(fixture) and not post)
    files=allowed(role,is_witness(fixture),post or (held and role=="windows"),held)
    args=["--index",*["--include="+p for p in base_files],"-"]
    git("checkout","--detach",BASE[role])
    git("apply","--check",*args,data=raw);git("apply",*args,data=raw)
    if post:
        added=post_patch(fixture)
        args=["--index",*["--include="+p for p in files],"-"]
        git("apply","--check",*args,data=added);git("apply",*args,data=added)
        digest=hashlib.sha256(raw+added).hexdigest()
    if held:
        for layer in held_layers(fixture,role):apply_held(layer,files)
        digest=held_digest(raw,fixture,role)
    assert sorted(git("diff","--cached","--name-only").decode().splitlines())==files
    tree=git("write-tree").decode().strip()
    if held:assert tree==held_tree(role,fixture),"scoped held-head source tree mismatch"
    env=os.environ.copy()
    for key in ("AUTHOR","COMMITTER"):
        env.update({f"GIT_{key}_NAME":"M0 CI",f"GIT_{key}_EMAIL":"m0-ci@example.invalid",f"GIT_{key}_DATE":"1735689600 +0000"})
    source=git("-c","commit.gpgSign=false","commit-tree",tree,"-p",BASE[role],"-F","-",
        data=f"lab: route4 opt-in stopped metadata {role}\n".encode(),env=env).decode().strip()
    git("checkout","--detach",source)
    assert (rev("HEAD"),rev("HEAD^"),rev("HEAD^{tree}"))==(source,BASE[role],tree)
    receipt=dict(schema="M0_ROUTE4_LEDGER_V1",platform=role,base_sha=BASE[role],fixture_sha=fixture,tree_sha=tree,source_sha=source,patch_sha256=digest,paths=files)
    (pathlib.Path(os.environ["RUNNER_TEMP"])/"inner-stall-source.json").write_text(json.dumps(receipt)+"\n",encoding="utf-8")
    export_env({"WBD_INNER_STALL_SOURCE":source,"WBD_M0_ROUTE4_BUILD":"1",
                **({"WBD_M0_HELD_HEAD_BUILD":"1"} if held else {}),
                **({"WBD_M0_HELD_MULTI_BUILD":"1"} if held_multi(fixture) else {})})
    print("WBD_ROUTE4_BUILD "+json.dumps(receipt))
def verify(reused_fixture=None,linux_fixture=None,win_run_override=None):
    fixture=reused_fixture or os.environ["GITHUB_SHA"]
    post=postauth(fixture)
    held=held_head(fixture)
    multi=held_multi(fixture)
    if multi:assert held and linux_fixture==HELD_MULTI_LINUX_FIXTURE and not (reused_fixture or win_run_override or post)
    elif held:assert not (reused_fixture or linux_fixture or win_run_override or post)
    if post:assert linux_fixture=="a9675757630f32df76c2f7ed321ed72f65944791"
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
        role_fixture=(linux_fixture or fixture) if role=="linux" else fixture
        raw,digest=unlocks(role_fixture)
        if role=="windows" and post:digest=hashlib.sha256(raw+post_patch(fixture)).hexdigest()
        if held:
            digest=held_digest(raw,fixture,role)
            assert r["tree_sha"]==held_tree(role,role_fixture)
        assert r["schema"]=="M0_ROUTE4_LEDGER_V1" and r["platform"]==role
        assert r["base_sha"]==BASE[role] and r["fixture_sha"]==role_fixture and r["patch_sha256"]==digest
        assert all(re.fullmatch("[0-9a-f]{40}",r[k]) for k in ("source_sha","tree_sha"))
        assert r["source_sha"]!=r["base_sha"]
        assert r["paths"]==allowed(role,is_witness(role_fixture),(post or held) and role=="windows",held)
    assert w["source_sha"]==dll["source_sha"]==go["source_sha"]
    assert l["source_sha"]==manifest["source_sha"] and manifest["architecture"]=="x86_64"
    if multi:assert l["source_sha"]=="79ca06a144f6ef051e1437712c5874686f252525"
    joined={"windows":w,"linux":l,"note":"same frozen bases; separate diagnostic binaries, not baseline hashes"}
    p=pathlib.Path("h2442-out");p.mkdir(exist_ok=True)
    (p/"inner-stall-build-identity.json").write_text(json.dumps(joined)+"\n",encoding="utf-8")
    export_env({"EXPECTED_LINUX_SHA":l["source_sha"],"EXPECTED_PRODUCT_SHA":w["source_sha"],"FROZEN_WIN_RUN":win_run_override or ("48481608186" if reused_fixture else os.environ["GITHUB_RUN_ID"])})
    print("WBD_ROUTE4_PAIR "+json.dumps(joined))
def verify_tail_packages():
    verify("a9675757630f32df76c2f7ed321ed72f65944791")
def verify_post_packages():
    current=os.environ["GITHUB_SHA"]
    linux="a9675757630f32df76c2f7ed321ed72f65944791"
    if b"[m0-ge20-postauth-late]" in git("show","-s","--format=%B",current):
        frozen="2173ad47fd72efb49184123a9744c3603356e04e"
        assert unlocks(current)==unlocks(frozen) and post_patch(current)==post_patch(frozen)
        verify(frozen,linux,win_run_override="48516472314")
    else:verify(linux_fixture=linux)

def precise_windows_clock_ns():
    import ctypes
    ticks=ctypes.c_uint64()
    ctypes.windll.kernel32.GetSystemTimePreciseAsFileTime(ctypes.byref(ticks))
    return (ticks.value-116444736000000000)*100

class WslClock:
    """One owned persistent command; never launch WSL anew per clock edge."""
    def __init__(self,script):
        import queue,threading
        self.queue=queue.Queue()
        self.serial=0
        self.proc=subprocess.Popen(["wsl.exe","-d","Ubuntu","-u","root","--exec","python3","-u",script,"clock"],
                                   stdin=subprocess.PIPE,stdout=subprocess.PIPE,encoding="ascii")
        def relay():
            for line in self.proc.stdout:self.queue.put(line.rstrip("\n"))
        threading.Thread(target=relay,name="owned-clock-read",daemon=True).start()
        try:assert self.queue.get(timeout=8)=="CLOCK_READY","no persistent WSL clock READY"
        except Exception:
            self.close()
            raise
    def sample(self):
        self.serial+=1
        m0=time.perf_counter_ns()
        w0=precise_windows_clock_ns()
        self.proc.stdin.write(str(self.serial)+"\n");self.proc.stdin.flush()
        q=self.queue.get(timeout=2)
        w1=precise_windows_clock_ns()
        m1=time.perf_counter_ns()
        seq,guest=map(int,q.split())
        assert seq==self.serial and 0<=w1-w0<=250_000_000,"no exact <=250ms clock response"
        assert abs((w1-w0)-(m1-m0))<=10_000_000,"Windows precise clock offset changed during clock response"
        return [guest-w1,guest-w0]
    def close(self):
        self.proc.stdin.close()
        try:self.proc.wait(2)
        except subprocess.TimeoutExpired:
            self.proc.terminate();self.proc.wait(3)
def clock_echo():
    print("CLOCK_READY",flush=True)
    for line in sys.stdin:
        assert re.fullmatch("[0-9]{1,3}",line.strip())
        print(line.strip(),time.time_ns(),flush=True)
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

def witness80_report(win_log,linux_log,leaf,router,win,linux,row,tx,rx):
    """Bounded metadata only. Follow a unique timeout to a copied immutable PN."""
    from collections import Counter,defaultdict
    import struct
    cap=1<<19
    host=leaf["tuple"][2]
    afload=tx["window_seconds"]==70
    assert leaf["status"]=="ROUTE_TWO_TAP_WITNESS" and leaf["sockets_closed"]
    if afload:
        assert leaf["observer"]=="AF_PACKET_OWNED_SEAL" and leaf["payload_disk_bytes"]==0
        assert leaf["stats_after_drain"]==[[0,0],[0,0]]
        counters=leaf["admission_counts"]
    else:
        assert leaf["pcap_deleted"]
        counters=leaf["pcap_stats"]
    assert leaf["clock_consistent"] and leaf["pkttypes"]==[0,4] and tuple(leaf["tuple"])==("10.248.82.2",443,host,41031)
    assert len(counters)==2 and all(a==b and not c and 0<a<cap for a,b,c in counters)
    assert leaf["truncated"]==leaf["overflow"]==[0,0]
    assert row["loss_pct"]==20 and row["jitter_ms"]==20 and row["added_rtt_ms"]==400
    q=row["witness_tail"]
    assert set(q["qdiscs"])=={"eth0","l4router0"}
    for dev,qd in q["qdiscs"].items():
        before=row["netem_before"]["qdiscs"][dev]
        assert (qd["handle"],qd["options"])==(before["handle"],before["options"])
        assert qd["options"]["delay"]=={"delay":.2,"jitter":.02,"correlation":.5}
        assert "loss-gemodel" in qd["options"] and qd["backlog"]==qd["qlen"]==0
        assert 16<=row["netem_observed_drop_pct"][dev]<=24
    assert row["peer_drain"]["receipt_present"],"not a real application drain"
    duration=tx["window_seconds"]
    natural_end=duration==52
    timed=duration in (52,70,180)
    window=row.get("witness_app_window_s",[4,16])
    assert duration==rx["window_seconds"] and duration in (18,52,70,180)
    assert tx["pressure_window_s"]==rx["pressure_window_s"]==window
    assert (window[0] in (40,60,80,105,130) and window[1]-window[0]==12) if timed else window==[4,16]
    if natural_end:
        assert window==[40,52] and leaf["natural_end"] and row["witness_quiet_tail"]["quiet"]
        [a,z]=row["witness_quiet_tail"]["reads"]
        assert z["wall_unix"]-a["wall_unix"]>=.20 and z["counts"]==a["counts"]
        assert rx["rx_end"]==tx["rx_end"]=="eof" and tx["sent"]==rx["received"] and tx["tx_sha256"]==rx["rx_sha256"]
    anchors=row["witness_clock_offsets"]
    assert len(anchors)==2 and all(0<=z-a<=250_000_000 for a,z in anchors)
    # Measured control round-trip bounds plus the fixture clock-tolerance pads,
    # never nearest-time matching. Linux and tap times share the same guest.
    off_lo=(min(a for a,_ in anchors)-100_000_000)//1000
    off_hi=(max(z for _,z in anchors)+100_000_000+999)//1000
    assert off_hi-off_lo<=400_000
    c0,c1,c2,c3=leaf["clock_ns"]
    data=router.read_bytes()
    assert 28<=len(data)<=28+32*cap*2 and (len(data)-28)%32==0
    assert struct.unpack("<4sQQQ",data[:28])==(b"RTF2",c0,c1,c2)
    tap={}
    for s,n,flag,a,b,p0,p1,q0,q1 in struct.iter_unpack("<IHHIIIIII",memoryview(data)[28:]):
        assert n and flag<=3 and ((a or b) or flag&1) and (s,n) not in tap
        for count,x,y in ((a,p0,p1),(b,q0,q1)):
            assert (count and 0<=x<=y<(1<<32)-1) or (not count and x==y==(1<<32)-1)
        tap[s,n]=(flag,a,b,p0+c0//1000,q0+c0//1000)
    clocks={};out={};actual_windows={};rto_counts={}
    if timed:
        plan=row["witness_plan"]
        token=plan["token"]
        assert "witness_plan_error" not in row and re.fullmatch(r"[0-9]+:[1-5]",token)
        assert abs(plan["app_anchor_us"]-rx["witness_clock_ns"][1]//1000)<=20_000
        assert plan["win_us"]==[plan["app_anchor_us"]+(window[0]-2)*1_000_000,plan["app_anchor_us"]+(window[1]+2)*1_000_000]
        assert leaf["timed_plan"][:3]==[token,*[v*1000 for v in plan["guest_us"]]]
        assert c0>=plan["guest_us"][0]*1000
        if natural_end:
            assert c3-c0<=24_100_000_000
            assert c3>=round(row["witness_quiet_tail"]["reads"][-1]["wall_unix"]*1e9)
        else:assert abs(c3-plan["guest_us"][1]*1000)<100_000_000
    for role,log,p in (("windows",win_log,win),("linux",linux_log,linux)):
        [m]=re.findall(rf"^WBD_ROUTE4_WITNESS_CLOCK role={role} start_us=(\d+) stop_us=(\d+) wall_error_us=(\d+) emissions=(\d+)$",log,re.M)
        begin,end,err,em=map(int,m)
        assert 0<=err<=50_000 and 0<begin<end and 0<=em<cap
        clocks[role]=(begin,end,max(10_000,err),em)
        if timed:
            pattern=rf"^WBD_ROUTE4_ACTIVE_WINDOW role={role} token={re.escape(token)} lo_us=(\d+) hi_us=(\d+) loaded_us=(\d+) rto_all=(\d+) rto_captured=(\d+)$"
            [mark]=re.findall(pattern,log,re.M)
            a,b,loaded,total,in_capture=map(int,mark)
            assert [a,b]==plan["win_us" if role=="windows" else "guest_us"]
            assert begin<=loaded<=a-300_000<a<b<end and b-a==16_000_000 and 0<=in_capture<=total
            actual_windows[role]=(a,b,loaded)
            rto_counts[role]={"actual_down_head_rto_total":total,"in_capture":in_capture,"outside_capture":total-in_capture}
        raw=p.read_bytes();n=int.from_bytes(raw[4:8],"little")
        assert raw[:4]==b"R4P2" and len(raw)==8+48*n and 0<n<cap
        assert log.splitlines().count(f"WBD_ROUTE4_NATIVE_STORE role={role} rows={n} limit={cap} row_width=48")==1
        [stop]=re.findall(rf"^WBD_ROUTE4_STOP role={role} host={re.escape(host)} retained={n} overflow=0 invalid=0 unresolved=0 fec_recovered=(\d+) fec_decoder_rejects=(\d+)$",log,re.M)
        rows=list(struct.iter_unpack("<QIIHHBB2xQQII",memoryview(raw)[8:]))
        assert all(begin<=x[7]<=x[8]<=end and x[3] for x in rows),"endpoint timestamp/outcome out of exact coverage"
        if timed:
            assert all(a<=x[7]<b and (role=="windows" or x[8]<b) for x in rows),"endpoint wrote outside planned recording"
        assert all((x[5]==1 and x[6]==1 and x[4] and x[0]) for x in rows) if role=="linux" else all(1<=x[5]<=8 and x[6]==0 for x in rows)
        out[role]=(rows,list(map(int,stop)))
    wb,we,wp,_=clocks["windows"];lb,le,lp,em=clocks["linux"]
    app_l=tx["witness_clock_ns"][1]//1000
    app_w=rx["witness_clock_ns"][1]//1000
    low,high=(v*1_000_000 for v in window)
    lo=max((c1+999)//1000,wb+off_hi+wp,lb+lp,app_l+low,app_w+off_hi+low)
    hi=min(c2//1000,we+off_lo-wp,le-lp,app_l+high,app_w+off_lo+high)
    if timed:
        w0,w1,_=actual_windows["windows"];l0,l1,_=actual_windows["linux"]
        lo=max(lo,w0+off_hi+wp,l0+lp)
        hi=min(hi,w1+off_lo-wp,l1-lp)
    assert hi-lo>=10_000_000,"no common guarded steady window"
    continued={}
    if afload:
        seal=leaf["seal_complete_guest_ns"]//1000
        assert 0<=seal-c3//1000<200_000,"uncertain close boundary"
        # The first complete local second after the latest possible seal.
        def post(bins,offset):
            start=max(0,(offset+999_999)//1_000_000+1)
            seq=bins[start:start+10]
            assert len(bins)==70 and len(seq)==10 and min(seq)>0,"10 positive app seconds after seal not proved"
            return {"seconds":[start,start+10],"bytes":sum(seq)}
        continued={"seal_guest_us":seal,"source":post(tx["accepted_tx_per_second"],seal-app_l),
                   "receiver":post(rx["rx_bytes_per_second"],seal-off_lo-app_w)}
    raw=linux.with_suffix(".emission.bin").read_bytes()
    assert raw[:4]==b"R4E1" and int.from_bytes(raw[4:8],"little")==em and len(raw)==8+24*em and 0<em<cap
    events=defaultdict(list);attempts=defaultdict(list)
    for z,n,why,v,e,t in struct.iter_unpack("<IHBxIIQ",memoryview(raw)[8:]):
        assert why in (1,2) and n and lb<=t<=le
        if timed:assert l0<=t<l1
        (attempts if why==2 else events)[z,n,v,e].append(t)
    if timed:assert sum(map(len,attempts.values()))==rto_counts["linux"]["in_capture"]
    wrows,wfec=out["windows"];lrows,lfec=out["linux"]
    lw=defaultdict(list);ww=defaultdict(list);mi=defaultdict(list)
    for p in lrows:
        lw[p[1],p[3]].append(p)
        mi[p[2],p[4],p[9],p[10]].append(p)
    for w in wrows:ww[w[1],w[3]].append(w)
    assert sum(w[5]==6 for w in wrows)>0,"original authenticated parity path not seen"
    def inspect(ident):
        c,e=attempts[ident],events[ident]
        if len(c)!=1 or len(e)!=1 or c[0]>e[0]:return "AMBIGUOUS_EMISSION",None
        p=mi[ident]
        if len(p)!=1:return ("NOT_COPIED_OR_NOT_JOINED" if not p else "AMBIGUOUS_COPIED_PN"),None
        p=p[0]
        if not lo<=c[0]<=e[0]<=p[7]<=p[8]<=hi-500_000:return "OUTSIDE_GUARDED_WINDOW",None
        k=p[1],p[3]
        flag,a,b,ta,tb=tap.get(k,(0,0,0,0,0));vs=ww[k]
        evidence={"inner_seq":ident[0],"inner_len":ident[1],"tsval":ident[2],"tsecr":ident[3],"pn":p[0],
                  "wire_key":k,"rto_emit_us":c[0],"taken_us":e[0],"xsk_bracket_us":list(p[7:9]),
                  "router_counts":[a,b],"router_first_us":[ta if a else None,tb if b else None]}
        if flag&1 or a>1 or b>1 or len(vs)>1 or len(lw[k])!=1:return "AMBIGUOUS_OR_EDGE",evidence
        if flag&2 or b and not a or vs and not b:return "OBSERVATION_CONTRADICTION",evidence
        if (a and ta+lp<p[7]) or (b and tb>hi):return "LATE_OR_OUTSIDE_GUARD",evidence
        if vs:
            w=vs[0]
            evidence["win_outcome"]=w[5]
            evidence["win_bound_us"]=[w[7]+off_lo-wp,w[8]+off_hi+wp]
            if evidence["win_bound_us"][1]>hi or evidence["win_bound_us"][0]<lo or w[7]+off_hi+wp<tb:
                return "LATE_OR_OUTSIDE_GUARD",evidence
            if w[5]==1 and w[0]==p[0] and (w[2],w[4])==ident[:2]:return "EXACT_ORIGINAL_AUTH",evidence
            return "WIN_PRE_SEEN_AUTH_UNPROVEN",evidence
        return "WINDOWS_PRE" if b else "ROUTER_EGRESS" if a else "ROUTER_INGRESS",evidence
    counts=Counter();hits=[];available=[]
    # Later corroborating source may be a non-RTO retry; tag it explicitly
    # as same-head later authentic original, not TCP owner advance.
    for k,ps in mi.items():
        if len(ps)!=1 or len(events[k])!=1:continue
        p=ps[0];key=p[1],p[3];ws=ww[key]
        if len(ws)!=1 or len(lw[key])!=1:continue
        w=ws[0];uu=tap.get(key)
        if uu and uu[:3]==(0,1,1) and w[5]==1 and w[0]==p[0] and (w[2],w[4])==k[:2] and w[7]+off_hi+wp>=uu[4] and w[7]+off_lo-wp>=lo:
            if lo<=events[k][0]<=p[7]<=p[8]<=hi-500_000 and p[7]-lp<=uu[3]<=uu[4]<=hi and w[8]+off_hi+wp<=hi-500_000:
                available.append((k[0],k[1],p[0],p[7],w[8]+off_hi+wp))
    for ident in attempts:
        tag,e=inspect(ident)
        if tag in ("WINDOWS_PRE","ROUTER_EGRESS","ROUTER_INGRESS"):
            later=[(time,pn) for seq,n,pn,at,time in available if seq==ident[0] and n>=ident[1] and pn!=e["pn"] and at>e["xsk_bracket_us"][1]]
            if not later:tag="NO_LATER_EXACT_SAME_HEAD_CUTOFF"
            else:
                cutoff,pn=min(later)
                if any(v is not None and v>cutoff for v in e["router_first_us"]):tag="LATE_OR_OUTSIDE_GUARD"
                else:
                    tag+="_NOT_OBSERVED_BY_CUTOFF"
                    e.update({"later_auth_pn":pn,"cutoff_guest_us":cutoff})
        counts[tag]+=1
        if len(hits)<48 and e is not None:hits.append({"result":tag,**e})
    negative={k:v for k,v in counts.items() if k.endswith("_NOT_OBSERVED_BY_CUTOFF")}
    state="WITNESSED_BOUNDARY" if negative else "INCONCLUSIVE_NO_QUALIFYING_MISSING_HOP"
    return {"status":state,"scope":"bounded 80M GE20, observations through T only, not physical drop",
            "common_guest_us":[lo,hi],"guest_minus_windows_us":[off_lo,off_hi],"clock_receipts":clocks,
            "target_rto_observations":dict(counts),"first_original":"NOT_ATTRIBUTED",
            "authenticated_later_same_head_not_owner":True,"qualified_positive_source_records":len(available),
            "router_keys":len(tap),"witnesses":hits,"windows_recovered_outputs":wfec[0],
            "windows_decoder_rejects":wfec[1],
            **({"acquisition":leaf["observer"],"same_domain_admission":counters,"business_after_seal":continued} if afload else {}),
            **({"declared_app_window_s":window,"actual_arm_guest_us":actual_windows["linux"],
                "actual_arm_windows_us":actual_windows["windows"],"rto_counts":rto_counts["linux"]} if timed else {})}

if __name__=="__main__":
    {"prepare":prepare,"verify":verify,"verify-tail-packages":verify_tail_packages,"verify-post-packages":verify_post_packages,"verify-held180-packages":lambda:verify(linux_fixture=HELD_MULTI_LINUX_FIXTURE),"clock":clock_echo}[sys.argv[1]]()
