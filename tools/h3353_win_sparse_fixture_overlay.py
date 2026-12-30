"""H3353 real sparse native Windows/WSL same-host A/B. Fixture only."""
import os
from pathlib import Path

BRANCH="experiment/m0-h3317-linux-fec-audit"
PRODUCT="cbbb4c014f40f2dc91f38abc1ca028f07653a37d"
assert os.environ["GITHUB_ACTIONS"]=="true" and os.environ["RUNNER_ENVIRONMENT"]=="github-hosted"
assert os.environ["GITHUB_REF"]=="refs/heads/"+BRANCH
assert os.environ["PRODUCT_SOURCE"]==os.environ["H3285_PEER_SOURCE"]==PRODUCT
assert os.environ["H3353_COMPARE_ARM"] in ("A","B")
assert os.environ["H3310_FORMAL_SECONDS"]=="120"
assert os.environ["WBD_WL_OUTER_REPAIR"]=="off"
assert os.environ["WBD_H3342_GAME_AUDIT"]=="1"
keys=("WBD_H3341_SHORT_REPAIR","WBD_H3342_GAME_SHORT_REPAIR")
isgame=os.environ["WBD_WL_PUBLIC_MODE"].startswith("game")
active=keys[int(isgame)]
assert os.environ.get(active)==("0" if os.environ["H3353_COMPARE_ARM"]=="A" else None)
assert os.environ.get(keys[1-int(isgame)]) is None
legacy=Path("tools/h3316_win_fec_grade_audit_fixture_overlay.py")
src=legacy.read_text(encoding="utf-8").replace("experiment/m0-h3310-windivert",BRANCH)
exec(compile(src,str(legacy),"exec"),{"__name__":"h3317_legacy_fixture","__file__":str(legacy)})

def patch(path,fn):
    p=Path("tools",path);s=p.read_text(encoding="utf-8")
    def exact(a,b):
        nonlocal s
        assert s.count(a)==1,(path,a[:100],s.count(a))
        s=s.replace(a,b)
    s=fn(s,exact)
    if s is None:raise AssertionError(path)
    compile(s,path,"exec");p.write_text(s,encoding="utf-8",newline="\n")

# Explicit same selector on actual Go client and WSL server, not only fixture host.
p=Path("tools/m0_wl_public_normal_e2e.py")
s=p.read_text(encoding="utf-8")
anchor=' WBD_M0_RX_PACKET_STATS=1 WBD_H3303_DIAG=1'
assert s.count(anchor)==1
s=s.replace(anchor,anchor+' WBD_H3342_GAME_AUDIT=1 "+(" "+os.environ["H3353_ACTIVE_SELECTOR"]+"=0" if os.environ["H3353_COMPARE_ARM"]=="A" else "")+"')
anchor=' w=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=log,stderr=subprocess.STDOUT,'
assert s.count(anchor)==1
s=s.replace(anchor,''' for k in ("WBD_H3341_SHORT_REPAIR","WBD_H3342_GAME_SHORT_REPAIR"):client_env.pop(k,None)
 if os.environ["H3353_COMPARE_ARM"]=="A":client_env[os.environ["H3353_ACTIVE_SELECTOR"]]="0"
 client_env["WBD_H3342_GAME_AUDIT"]="1"
 (out/"h3353-win-env.json").write_text(json.dumps({k:client_env.get(k) for k in ("WBD_H3341_SHORT_REPAIR","WBD_H3342_GAME_SHORT_REPAIR","WBD_H3342_GAME_AUDIT")}))
'''+anchor)
compile(s,str(p),"exec");p.write_text(s,encoding="utf-8",newline="\n")

# Reuse established paced UDP payload validation + native setup, ownership,
# topology, GE readback, driver and package verification. Replace ONLY formal
# workload and observer: there is no bulk TCP, bulk UDP or direct probe flow.
p=Path("tools/m0_outer_win_starvation.py")
s=p.read_text(encoding="utf-8")
i=s.rindex('if __name__ == "__main__":')
s=s[:i]+'''
SECONDS=TOTAL=120
PRE=POST=0
UDP={}
TCP_FLOWS=()
VOICE={"voice50":(45931,50)}

def h3353_endpoint(args):
    role,lease,origin,gate,token=args
    assert role in ("client","server") and (role=="client")== (os.name=="nt")
    assert (lease,origin)==("10.66.0.2","10.66.0.1")
    if role=="client":assert win_affinity(mask=int(os.environ["H3288_WIN_APP_MASK"]))[0]==int(os.environ["H3288_WIN_APP_MASK"])
    print(json.dumps(voice_endpoint(role,"voice50",lease,origin,Path(gate),token),separators=(",",":")),flush=True)

def run_case(out,server_cmd,unix,lease,origin,clean_path,sample_resources=None,win_pid=None,wsl_base=None):
    fixture_guard(os.environ)
    assert (lease,origin)==("10.66.0.2","10.66.0.1")
    assert sample_resources is not None and win_pid is not None and wsl_base is not None
    gate=out/"outer-starve-gate"
    logs={r:out/("outer-starve-voice50-"+r+".log") for r in ("client","server")}
    row={"status":"INCOMPLETE","seconds":120,"source":PRODUCT,"harness":os.environ["GITHUB_SHA"],
         "mode":os.environ["WBD_WL_PUBLIC_MODE"],"backend":os.environ["H3310_EXPECT_BACKEND"],
         "arm":os.environ["H3353_COMPARE_ARM"],"cpu_samples":[],"scheduler":"flow-fair"}
    procs={}
    try:
        row["affinity"]=affinity_setup(win_pid,wsl_base)
        pid=int((out/"linux-server.pid").read_text().strip())
        envraw=subprocess.check_output([*wsl_base,"cat",f"/proc/{pid}/environ"])
        selectors=("WBD_H3341_SHORT_REPAIR","WBD_H3342_GAME_SHORT_REPAIR","WBD_H3342_GAME_AUDIT")
        envrows=dict(x.decode(errors="replace").split("=",1) for x in envraw.split(b"\\0") if b"=" in x)
        row["linux_env"]={k:envrows.get(k) for k in selectors}
        row["windows_env"]=json.loads((out/"h3353-win-env.json").read_text())
        expected={k:None for k in selectors};expected[selectors[2]]="1"
        if row["arm"]=="A":expected[os.environ["H3353_ACTIVE_SELECTOR"]]="0"
        assert row["windows_env"]==row["linux_env"]==expected,(row["windows_env"],row["linux_env"],expected)
        token=secrets.token_hex(16);app=Path(__file__).resolve()
        for role in ("server","client"):
            argv=("-u",str(app) if role=="client" else unix(app),"h3353-endpoint",role,lease,origin,
                  str(gate) if role=="client" else unix(gate),token)
            cmd=[sys.executable,*argv] if role=="client" else server_cmd("taskset","-c",os.environ["H3288_WSL_APP_CORES"],"python3",*argv)
            with logs[role].open("w",encoding="utf-8") as f:procs[role]=subprocess.Popen(cmd,stdout=f,stderr=subprocess.STDOUT)
            ready(procs[role],logs[role],"STARVE_ENDPOINT_READY")
        with clean_path() as readback:
            row["clean_underlay"]=readback
            epoch=time.time_ns()+1_500_000_000
            stage=gate.with_suffix(".pending");stage.write_text(str(epoch),encoding="ascii");stage.replace(gate)
            begin=time.monotonic()+(epoch-time.time_ns())/1e9
            def sample():
                row["cpu_samples"].append({"monotonic_s":time.monotonic(),**sample_resources(),"windows_cores":win_core_sample(),"native_worker_times":native_worker_times(out/"client.log")})
            for offset in range(0,121,10):
                time.sleep(max(0,begin+offset-time.monotonic()))
                sample()
            for proc in procs.values():proc.wait(timeout=45)
        assert all(x.returncode==0 for x in procs.values())
        data={r:json.loads(p.read_text(encoding="utf-8").splitlines()[-1]) for r,p in logs.items()}
        row["gates"]={r:d["gate"] for r,d in data.items()}
        assert len({g["epoch_ns"] for g in row["gates"].values()})==1 and all(abs(g["release_skew_ms"])<=1000 for g in row["gates"].values())
        a,b=data["client"],data["server"];accepted=set(a["accepted"]);fwd={int(k):v for k,v in b["arrivals"].items()};echo={int(k):v for k,v in a["arrivals"].items()}
        assert set(echo)<=set(fwd)<=accepted and all(0<=q<6000 for q in accepted)
        assert a["invalid"]==b["invalid"]==0 and len(accepted)>=5700
        phase=voice_merge(data)["phases"]["pressure"]
        phase["deadline_misses"]={str(ms):sum(i not in echo or echo[i][0]>ms*1e6 for i in accepted) for ms in (450,500)}
        phase["deadline_all_scheduled"]={str(ms):6000-len(accepted)+v for ms,v in phase["deadline_misses"].items()}
        row["echo"]={"phase":phase,"accepted_ids":sorted(accepted),"forward_ids":sorted(fwd),"echo_rtt_ns":{i:v[0] for i,v in echo.items()},
                     "forward_duplicates":b["duplicate"],"echo_duplicates":a["duplicate"],"socket_drops":b["socket_drops"],"echo_errors":b["echo_errors"],
                     "blocked":a["blocked"],"skipped":a["skipped"],"invalid":a["invalid"]+b["invalid"],"rate":50,"payload_bytes":128,"planned":6000}
        first,last=row["cpu_samples"][0],row["cpu_samples"][-1];span=last["monotonic_s"]-first["monotonic_s"]
        row["cpu"]={"sample_window_s":span}
        for plane in ("windows_host","linux_guest"):
            x,y=first[plane],last[plane];cp=y["processes"][0]["cpu_s"]-x["processes"][0]["cpu_s"]
            row["cpu"][plane]={"process_cpu_s":cp,"core_equivalent":cp/span,"peak_rss_kib":y["processes"][0].get("peak_rss_kib")}
        row["status"]="MEASURED"
    finally:
        for proc in procs.values():
            if proc.poll() is None:proc.kill();proc.wait(timeout=5)
        gate.unlink(missing_ok=True);gate.with_suffix(".pending").unlink(missing_ok=True)
        dump(out/"outer-starvation.json",row)
    return row

def h3353_observer(out,dest,arm,pinned):
    mode=os.environ["WBD_WL_PUBLIC_MODE"]; grade=int(os.environ["H3316_FEC_GRADE"])
    read=lambda f:json.loads((out/f).read_text(encoding="utf-8-sig"))
    report=read(mode+"-report.json");qos=read("outer-qos.json");work=read("outer-starvation.json")
    assert report["mode_public"]=="PASS_ACTUAL_WINDOWS_LINUX_NATIVE_"+mode and report["stop"]==qos["stop"]=="PASS_BOTH_OWNED"
    assert work["status"]=="MEASURED" and work["source"]==qos["source"]==report["product_binary_source"]==report["linux_binary_source"]==PRODUCT
    assert report["original_outer_repair_effective"]["enabled"]==0 and report["original_outer_repair_effective"]["windows"] and report["original_outer_repair_effective"]["linux"]
    assert manifests(out)==pinned
    assert work["clean_underlay"]["profile"]=="ge20" and work["clean_underlay"]["nominal_added_rtt_ms"]==400
    assert set(work["clean_underlay"]["h3307_outer_only"])=={"up","down"}
    game=mode.startswith("game");lanes=int(mode[4]) if game else 1
    start="H3342_GAME_SHORT_REPAIR_START " if game else "H3341_SHORT_REPAIR_START "
    stop="H3342_GAME_SHORT_REPAIR_STOP " if game else "H3341_SHORT_REPAIR_STOP "
    expected=0 if work["arm"]=="A" else 1
    receipt={}
    def records(log,mark):
        return [{k:int(v) if v.isdigit() else v for k,v in re.findall(r"(\\w+)=([^\\s]+)",l.split(mark,1)[1])} for l in log.splitlines() if mark in l]
    for role in ("client","server"):
        log=(out/f"mode-results/{mode}/{role}.log").read_text(encoding="utf-8",errors="replace")
        (dest/(role+"-native.log")).write_text(redact(log),encoding="utf-8")
        starts=records(log,start);stops=records(log,stop)
        assert starts and stops and all(x.get("enabled")==expected and x.get("profile")==grade for x in starts),(role,starts,stops)
        assert all(x["copied"]<=x["planned"] and (x["planned"]==x["copied"]==0 if expected==0 else True) for x in stops),(role,stops)
        if role=="client":
            if work["backend"]=="divert":assert "WBD_DIVERT_COLD_HANDOFF same_rx_tx_handles=1" in log and "WBD_DIVERT_RX_STOP " in log and "WBD_DIVERT_TX_STOP " in log and "WBD_DIVERT_FATAL " not in log
            else:assert "WBD_XDP_TX_STOP " in log and "WBD_XDP_RX_STOP " in log and "WBD_DIVERT_OPEN " not in log
            assert "wal_restored=1 rust_stopped=1" in log
        if game:
            m4=records(log,"H3342_GAME_M4_STOP ")
            assert m4,(role,"missing actual physical Game audit")
            assert all(x.get("lanes")==lanes for x in starts+stops)
            extra=[sum(x.get("lane"+str(i),0) for x in stops) for i in range(lanes)]
            physical=[sum(x.get("repair_lane"+str(i),0) for x in m4) for i in range(lanes)]
            assert all(0<=x<=y for x,y in zip(extra,physical)),(role,extra,physical)
            base=[y-x for x,y in zip(extra,physical)]
        else:
            m4=records(log,"WBD_FEC_MAX_PIPELINE_STOP ")
            extra=[sum(x["copied"] for x in stops)]
            physical=None
            base=[sum(x.get("driver_copied",x.get("repair_copied",0)) for x in m4)]
        hist=[l for l in log.splitlines() if "H3344_NORMAL_FEC_CLASS_STOP " in l]
        receipt[role]={"starts":starts,"stops":stops,"m4":m4,"extra_lane_copied":extra,"all_repair_lane_copied":physical,"base_lane_copied":base,"class_hist":hist,
                       "driver":[l for l in log.splitlines() if any(k in l for k in ("WBD_XDP_TX_STOP ","WBD_XDP_RX_STOP ","WBD_DIVERT_TX_STOP ","WBD_DIVERT_RX_STOP ","WBD_GAME_FEC_PIPELINE_STOP ","WBD_M0_ARCH_L4_STOP "))]}
    work["receipts"]=receipt;work["outer_repair"]=report["original_outer_repair_effective"]
    brief={k:work[k] for k in ("arm","backend","mode","seconds","source","cpu","windows_env","linux_env","outer_repair","receipts")}
    brief["echo"]={k:v for k,v in work["echo"].items() if k not in ("accepted_ids","forward_ids","echo_rtt_ns")}
    brief["underlay"]=work["clean_underlay"]
    dump(dest/"h3353-actual.json",work)
    print("H3353_WIN_SPARSE_ACTUAL "+json.dumps(brief,separators=(",",":")),flush=True)
    return work

def paired():
    fixture_guard(os.environ,paired=True)
    out=Path("result/wl-public");ev=Path("result/outer-win-starvation")
    ev.mkdir(parents=True,exist_ok=False);pinned=manifests(out)
    assert pinned["dll"]["source_sha"]==pinned["go"]["source_sha"]==PRODUCT
    assert pinned["dll"]["lab"] is False and pinned["dll"]["probe_features"] is False
    for name,value in (("wbd_engine.dll",pinned["dll"]["dll"]),("wbd-client.exe",pinned["go"]["exe"]),("wbd-client-embedded.exe",pinned["go"]["exe"])):assert digest(out/name)==value
    linux=json.loads(Path("linux-product/manifest.json").read_text());assert linux["source_sha"]==PRODUCT and linux["production_release"] and not linux["test_probe_exports"]
    backend=os.environ["H3310_EXPECT_BACKEND"];arm="0" if backend=="xdp" else "1"
    dest=ev/arm;dest.mkdir()
    env=dict(os.environ,WBD_WINDOWS_CARRIER=backend,WBD_PACKET_SCHEDULER="flow-fair",H3302_WIN_ARM=arm)
    env.pop("WBD_H3299_DELAYED_MIDDLE_RETRANS",None);env.pop("WBD_H3303_WIN_UPLINK_ADAPTIVE",None)
    result={"source":PRODUCT,"status":"INCOMPLETE","returncodes":{},"arms":[]}
    try:
        with tempfile.TemporaryDirectory(prefix="h3353-raw-",ignore_cleanup_errors=True) as td:
            local=Path(td)/"raw.log"
            with local.open("w",encoding="utf-8") as log:
                rc=subprocess.run(["pwsh","-NoProfile","-File","tools/m0_outer_windows.ps1"],env=env,stdout=log,stderr=subprocess.STDOUT).returncode
            archive(out,dest,local);result["returncodes"][arm]=rc
            if rc:print((dest/"fixture.log").read_text(encoding="utf-8"),flush=True);raise RuntimeError("owned original arm failure")
            row=h3353_observer(out,dest,arm,pinned);result.update(status="MEASURED",arms=[row])
    finally:dump(ev/"result.json",result)

if __name__=="__main__":
    if sys.argv[1:]==["paired"]:paired()
    elif len(sys.argv)==7 and sys.argv[1]=="h3353-endpoint":h3353_endpoint(sys.argv[2:])
    else:raise SystemExit("H3353 sparse only")
'''
compile(s,str(p),"exec");p.write_text(s,encoding="utf-8",newline="\n")
print("H3353 sparse-only true native fixture ready")
