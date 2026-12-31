"""Actual original Windows Normal MBB and Game2/4 selected-slot rotation."""
import json,os,pathlib,re,select,socket,subprocess,sys,time
from h3363_win_rotation_memory import sample

TURNS=12
COOLDOWN_SECONDS=120

def echo():
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sock:
        sock.bind(("10.66.0.1",45903))
        print("WINDOWS_ROTATION_ECHO_READY",flush=True)
        sock.settimeout(.5)
        until=time.monotonic()+1000
        while time.monotonic()<until:
            try:data,peer=sock.recvfrom(2048)
            except socket.timeout:continue
            sock.sendto(data,peer)

def measure_rotation(root,out,unix,win,server):
    script=root/"tools/m0_winxdp_windows_rotation.py"
    logs=out/"windows-timer-echo.log"
    with logs.open("w") as f:
        p=subprocess.Popen(["wsl.exe","-d","Ubuntu","-u","root","--","python3","-u",unix(script),"echo"],stdout=f,stderr=subprocess.STDOUT)
        try:
            until=time.monotonic()+10
            while "WINDOWS_ROTATION_ECHO_READY" not in logs.read_text(errors="replace"):
                if p.poll() is not None or time.monotonic()>=until:raise RuntimeError("rotation UDP echo not ready")
                time.sleep(.1)
            # 100pps independent offered packets; no stop-and-wait at
            # a 400ms RTT, no app retry, and no catch-up send burst.
            start=time.monotonic();seq=0;receipts=[];errors=[];gen_receipts={}
            sent={};seen=set();ready=0;retired=0;mbb=False;last_log=0.;next_send=start;drain_until=None
            game=os.environ['WBD_WL_PUBLIC_MODE'].startswith('game')
            divert_normal=os.environ.get('WBD_WINDOWS_CARRIER')=='divert' and not game
            retirement_ms={};post_retirement_receipts={}
            fault=os.environ.get("WBD_XDP_CANDIDATE_FAILURE")=="1"
            assert not fault and not game, "H3363 Normal-only memory scope"
            target=TURNS+1
            next_sample=start
            failure_at=None;failure_seen=False
            prefix=b"WBD_WINDOWS_TIMER_NATIVE/"
            with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sock:
                sock.bind(("10.66.0.2",0));sock.setblocking(False)
                while True:
                    now=time.monotonic()
                    if win.poll() is not None or server.poll() is not None:raise RuntimeError("owner exited during timer rotation")
                    if now>=next_sample:
                        sample(win,out,ready,retired,label="business")
                        next_sample=now+5
                    if now-last_log>=.25:
                        client=(out/"client.log").read_text(errors="replace")
                        ready=client.count("WBD_WINDOWS_CLIENT_READY")+client.count("WBD_WINDOWS_GAME_SINGLE_LANE_READY" if game else "WBD_WINDOWS_NORMAL_MBB_GENERATION_READY")
                        retired=client.count("WBD_WINDOWS_GAME_SINGLE_LANE_OLD_STOP" if game else "WBD_WINDOWS_NORMAL_MBB_OLD_EXACT_STOP")
                        mbb="scope=normal_mbb" in client
                        if divert_normal:
                            retirement_ms={int(g)+1:int(at) for g,at in re.findall(r'WBD_WINDOWS_NORMAL_MBB_OLD_EXACT_STOP generation=(\d+) os_anchor_retained=(?:true|false) native_rx_joined=1 unix_ms=(\d+)',client)}
                        last_log=now
                        if fault and not failure_seen:
                            marker="WBD_WINDOWS_GAME_SINGLE_LANE_RETRY" if game else "WBD_WINDOWS_NORMAL_MBB_CANDIDATE_FAILED fatal=false"
                            if marker in client:
                                assert ready==1 and retired==0,client[-4000:]
                                failure_at=now-start
                                subprocess.run(["wsl.exe","-d","Ubuntu","-u","root","--","python3",unix(root/"tools/m0_wl_netem.py"),"candidate-release",unix(out),"rotation-400ms-loss0"],check=True,timeout=25)
                                failure_seen=True
                    if drain_until is None and (now-start>=750 or (ready>=target and gen_receipts.get(target,0)>=20 and (not (mbb or game) or retired>=target-1) and (not divert_normal or post_retirement_receipts.get(target,0)>=20))):
                        drain_until=now+1.5
                    if drain_until is not None and now>=drain_until:break
                    if drain_until is None and now>=next_send:
                        data=prefix+str(seq).encode()
                        try:
                            sock.sendto(data,("10.66.0.1",45903))
                            sent[seq]=(now,ready,time.time_ns()//1_000_000)
                        except OSError as err:
                            errors.append({"seq":seq,"phase":"send","error":repr(err)})
                        seq+=1
                        next_send=now+.01
                    timeout=.01 if drain_until is not None else max(0.,min(.01,next_send-time.monotonic()))
                    if not select.select([sock],[],[],timeout)[0]:continue
                    while True:
                        try:response,peer=sock.recvfrom(2048)
                        except BlockingIOError:break
                        except OSError as err:
                            errors.append({"phase":"receive","error":repr(err)})
                            break
                        if peer[0]!="10.66.0.1" or not response.startswith(prefix):continue
                        try:i=int(response[len(prefix):])
                        except ValueError:continue
                        if i not in sent or i in seen:continue
                        seen.add(i)
                        at=time.monotonic();sent_at,gen,sent_ms=sent[i]
                        receipts.append({"seq":i,"elapsed_ms":round((at-start)*1000,3),
                            "rtt_ms":round((at-sent_at)*1000,3),"ready_generation":gen,
                            "sent_unix_ms":sent_ms,"received_unix_ms":time.time_ns()//1_000_000})
                        gen_receipts[gen]=gen_receipts.get(gen,0)+1
                        if gen in retirement_ms and sent_ms>retirement_ms[gen]:
                            post_retirement_receipts[gen]=post_retirement_receipts.get(gen,0)+1
            # Capture the completed business/rotation evidence before no-app cooldown.
            (out/"h3363-business-client.log").write_text((out/"client.log").read_text(errors="replace"))
            (out/"h3363-business-server.log").write_text((out/"server.log").read_text(errors="replace"))
            rtts=sorted(r["rtt_ms"] for r in receipts)
            # Retain original full-run gate; attribute the worst gaps by
            # send generation and actual send spacing, not just promotion.
            worst_gaps=sorted(({"gap_ms":round(b["elapsed_ms"]-a["elapsed_ms"],3),
                "before":a,"after":b,
                "send_delta_ms":round((b["elapsed_ms"]-b["rtt_ms"])-(a["elapsed_ms"]-a["rtt_ms"]),3)}
                for a,b in zip(receipts,receipts[1:])),key=lambda v:v["gap_ms"],reverse=True)[:8]
            result={"scope":"WINDOWS_GAME_SHARED_SLOT" if game else "WINDOWS_NORMAL_MBB_SAME_WINTUN" if mbb else "WINDOWS_FULL_GENERATION_RENEWAL_NOT_HOT_LANE",
                "sent":seq,"socket_accepted":len(sent),"received":len(receipts),
                "missing":seq-len(receipts),"generation_receipts":gen_receipts,
                "socket_errors":errors,"post_retirement_receipts":post_retirement_receipts,"same_socket":True,"send_interval_ms":10,
                "rtt_p50_ms":rtts[len(rtts)//2] if rtts else None,
                "rtt_p99_ms":rtts[min(len(rtts)-1,int(len(rtts)*.99))] if rtts else None,
                "max_successful_receive_gap_ms":max((b["elapsed_ms"]-a["elapsed_ms"] for a,b in zip(receipts,receipts[1:])),default=None),
                "worst_receipt_gaps":worst_gaps,"receipts":receipts}
            if fault:result.update(candidate_failure_seen=failure_seen,candidate_failure_elapsed_s=failure_at)
            (out/"windows-timer-business.json").write_text(json.dumps(result,indent=2))
            if fault and not failure_seen:raise RuntimeError("no real candidate failure observed")
            if not all(gen_receipts.get(i,0)>0 for i in range(1,target+1)):
                raise RuntimeError("missing same-socket business in every actual rotation interval: "+str(gen_receipts))
            if ready<target or retired<TURNS:raise RuntimeError("not enough actual completed rotations")
            sample(win,out,ready,retired,label="pre_cooldown")
            cool=time.monotonic()+COOLDOWN_SECONDS
            # No app sends during cooldown; scheduled lane renewal/Health may
            # still occur. Record their actual counts, never label this as
            # rotation disabled or a full process idle guarantee.
            while time.monotonic()<cool:
                client=(out/"client.log").read_text(errors="replace")
                cool_ready=client.count("WBD_WINDOWS_CLIENT_READY")+client.count("WBD_WINDOWS_NORMAL_MBB_GENERATION_READY")
                cool_retired=client.count("WBD_WINDOWS_NORMAL_MBB_OLD_EXACT_STOP")
                sample(win,out,cool_ready,cool_retired,label="cooldown_no_app")
                time.sleep(min(5,max(0,cool-time.monotonic())))
            sample(win,out,cool_ready,cool_retired,label="pre_owned_stop")
            # Save diagnostic evidence even on continuity failure. Final
            # post-Stop audit enforces zero missing and exact retirement.
            return {k:v for k,v in result.items() if k!="receipts"}
        finally:
            if p.poll() is None:p.terminate()
            try:p.wait(timeout=3)
            except subprocess.TimeoutExpired:p.kill()

def audit_stop(out):
    client=(out/"client.log").read_text(errors="replace")
    server=(out/"server.log").read_text(errors="replace")
    if os.environ.get("WBD_XDP_CANDIDATE_FAILURE")=="1":return audit_candidate_failure(out,client,server)
    if "scope=normal_mbb" not in client:raise RuntimeError("H3363 missing real Normal MBB")
    return audit_normal_mbb(out,client,server)
    if "scope=game_slot" in client:return audit_game_slot(out,client,server)
    arms=[tuple(map(int,x)) for x in re.findall(r"WBD_WINDOWS_TIMER_ROTATION_ARMED min_ms=(\d+) max_ms=(\d+) actual_delay_ms=(\d+) scope=full_generation unix_ms=(\d+)",client)]
    dues=[int(x) for x in re.findall(r"WBD_WINDOWS_TIMER_ROTATION_DUE scope=full_generation unix_ms=(\d+)",client)]
    generations=[int(x) for x in re.findall(r"WBD_WINDOWS_TIMER_ROTATION_REAUTHORIZE generation=(\d+) previous_native_joined=1",client)]
    ports=[tuple(map(int,x)) for x in re.findall(r"WBD_WINDOWS_COLD_TLS_CLIENT_PORT generation=(\d+) configured_port=\d+ source_port=(\d+)",client)]
    rss=[tuple(map(int,x)) for x in re.findall(r"WBD_XDP_RX_READY ifindex=(\d+) queues=(\d+) port=(\d+) ports=(\d+) slots_per_queue=",client)]
    stops=client.count("WBD_XDP_RX_STOP ")
    ready=client.count("WBD_WINDOWS_CLIENT_READY")
    result={"armed":arms,"due_unix_ms":dues,"reauthorized":generations,"cold_ports":ports,"rss":rss,"rx_stops":stops,
            "ready":ready,"server_authenticated_ready":server.count("V4_ORIGINAL_GO_GAME_NATIVE_READY role=server")+server.count("V4_PUBLIC_MULTI_SESSION_READY role=server"),
            "physical_path_events":client.count("WBD_WINDOWS_NATIVE_PATH_REAUTHORIZE"),
            "game4_single_lane_hot_swap":False}
    (out/"windows-timer-audit.json").write_text(json.dumps(result,indent=2))
    assert len(arms)>=3 and len(dues)>=2 and generations[:2]==[2,3],result
    assert all(lo==30000 and hi==35000 and lo<=delay<=hi for lo,hi,delay,_ in arms),arms
    assert all(0<=due-(arm[3]+arm[2])<=2000 for due,arm in zip(dues,arms)),(dues,arms)
    assert len({x[1] for x in ports[:3]})==3 and [x[0] for x in ports[:3]]==[1,2,3],ports
    steady=[x for x in rss if x[3] in (1,4) and x[2] in {p[1] for p in ports}]
    assert len(steady)>=3 and all(x[1]==1 for x in steady) and len({x[0] for x in steady})==1,rss
    assert ready==3 and stops>=ready and not result["physical_path_events"],result
    if any(x[3]==4 for x in steady):
        group_ports=[(int(lane),int(port)) for lane,port in re.findall(r"V4_PUBLIC_GAME_GROUP_LANE_READY role=server lanes=4 lane=(\d+) client_port=(\d+) server_port=443 protected_TLS=1 original_Rust_M4=1 grouped_commit=1",server)]
        assert group_ports==[(lane,base+lane-1) for _,base in ports[:3] for lane in range(1,5)],group_ports
        assert server.count("V4_PUBLIC_GAME_SERVER_B_CLIENT_READY role=server lanes=4 source=authenticated_client_native_Health promoted=1")==2,result
        assert server.count("V4_PUBLIC_GAME_GROUP_STOP_DRAINED reason=same-protected-cohort-grace-expired")>=1,result
        result["server_authenticated_groups"]=3
    else:
        from m0_wl_public_mss_contract import verified_plan028_shared_manual_two_generation_v4_mss
        result["server_authenticated_generations"]=verified_plan028_shared_manual_two_generation_v4_mss(client,server,1460,expected_sessions=(1,2,2))
    (out/"windows-timer-audit.json").write_text(json.dumps(result,indent=2))
    return result

def audit_normal_mbb(out,client,server):
    from m0_wl_public_mss_contract import verified_plan028_shared_manual_two_generation_v4_mss
    full_client=client
    client=(out/"h3363-business-client.log").read_text(errors="replace")
    server=(out/"h3363-business-server.log").read_text(errors="replace")
    business=json.loads((out/"windows-timer-business.json").read_text())
    ready=[tuple(map(int,x)) for x in re.findall(r"WBD_WINDOWS_NORMAL_MBB_GENERATION_READY generation=(\d+) local_port=(\d+) grace_ms=(\d+) unix_ms=(\d+) original_tls=1 authenticated_candidate_rx=1 same_wintun=1",client)]
    retired=[(int(g),anchor=="true",int(at)) for g,anchor,at in re.findall(r"WBD_WINDOWS_NORMAL_MBB_OLD_EXACT_STOP generation=(\d+) os_anchor_retained=(true|false) native_rx_joined=1 unix_ms=(\d+)",client)]
    arms=[tuple(map(int,x)) for x in re.findall(r"WBD_WINDOWS_TIMER_ROTATION_ARMED min_ms=(\d+) max_ms=(\d+) actual_delay_ms=(\d+) scope=normal_mbb unix_ms=(\d+)",client)]
    dues=[int(x) for x in re.findall(r"WBD_WINDOWS_TIMER_ROTATION_DUE scope=normal_mbb unix_ms=(\d+)",client)]
    native=[tuple(map(int,x)) for x in re.findall(r"WBD_WINDOWS_NORMAL_MBB_PROMOTED old_owner=(\d+) new_owner=(\d+) old_rx_alive=1 same_wintun=1 grace_ms=(\d+)",client)]
    native_retired=[tuple(map(int,x)) for x in re.findall(r"WBD_WINDOWS_NORMAL_MBB_OLD_RX_RETIRED owner=(\d+) old_port=(\d+) native_rx_joined=1",client)]
    changes=[(int(p),int(a)) for p,a in re.findall(r"WBD_XDP_RX_PORT_CHANGE port=(\d+) add=(\d+) same_program_umem=1",client)]
    rss=[tuple(map(int,x)) for x in re.findall(r"WBD_XDP_RX_READY ifindex=(\d+) queues=(\d+) port=(\d+) ports=(\d+) slots_per_queue=",client)]
    ports=[tuple(map(int,x)) for x in re.findall(r"WBD_WINDOWS_COLD_TLS_CLIENT_PORT generation=(\d+) configured_port=\d+ source_port=(\d+)",client)]
    result={"scope":"WINDOWS_NORMAL_MBB_SAME_WINTUN","ready":1+len(ready),"promotions":ready,
      "retired":retired,"native_promotions":native,"native_retired":native_retired,"armed":arms,
      "due_unix_ms":dues,"cold_ports":ports,"port_changes":changes,"rss":rss,
      "os_applies":client.count("WBD_WINDOWS_NATIVE_APPLIED_V1"),
      "initial_ready":client.count("WBD_WINDOWS_CLIENT_READY"),"os_stops":full_client.count("WBD_WINDOWS_NATIVE_DISCONNECTED_V1"),
      "rx_stops":full_client.count("WBD_XDP_RX_STOP "),"tx_stops":full_client.count("WBD_XDP_TX_STOP "),
      "server_promotions":server.count("source=authenticated_client_native_Health old_route_promoted=1"),
      "physical_path_events":client.count("WBD_WINDOWS_NATIVE_PATH_REAUTHORIZE"),
      "missing":business["missing"],"socket_errors":len(business["socket_errors"]),
      "max_gap_ms":business["max_successful_receive_gap_ms"]}
    (out/"windows-timer-audit.json").write_text(json.dumps(result,indent=2))
    assert len(ready)==len(retired)==len(native)==len(native_retired)==TURNS,result
    assert [x[0] for x in ready]==list(range(2,TURNS+2)) and [x[0] for x in retired]==list(range(1,TURNS+1)),result
    assert [x[1] for x in retired]==[True]+[False]*(TURNS-1),result
    assert len(arms)>=TURNS+1 and len(dues)==TURNS and all(lo==30000 and hi==35000 and lo<=d<=hi for lo,hi,d,_ in arms),result
    # Unix millisecond truncation and sub-ms timer rounding can differ by 1ms.
    assert all(-1<=due-(arm[3]+arm[2])<=2000 for due,arm in zip(dues,arms)),result
    assert len(ports)==TURNS+1 and len({p for _,p in ports})==TURNS+1,result
    divert=os.environ.get('WBD_WINDOWS_CARRIER')=='divert'
    if not divert:assert changes==[(ports[j][1],1 if k==0 else 0) for i in range(TURNS) for k,j in enumerate((i+1,i))],result
    assert all(native[i][1]==native[i+1][0] for i in range(TURNS-1)) and all(native_retired[i]==(native[i][0],ports[i][1]) for i in range(TURNS)),result
    for i,(g,port,grace,at) in enumerate(ready):
        assert 10000<=grace<=20000 and native[i][2]==grace and port==ports[i+1][1],result
        assert grace-500<=retired[i][2]-at<=grace+5000,result
    if not divert:
        assert len(rss)==1 and rss[0][1]==1 and rss[0][2]==ports[0][1],result
        assert result["os_applies"]==result["initial_ready"]==result["os_stops"]==result["rx_stops"]==result["tx_stops"]==1,result
    else:
        adopt=[int(x) for x in re.findall(r"WBD_H3357_DIVERT_RX_PORT_ADOPTED port=(\d+)",client)]
        remove=[int(x) for x in re.findall(r"WBD_H3357_DIVERT_RX_PORT_RETIRED port=(\d+)",client)]
        txswap=[tuple(map(int,x)) for x in re.findall(r"WBD_H3357_DIVERT_TX_PORT_PROMOTED old=(\d+) new=(\d+)",client)]
        opened=[tuple(map(int,x)) for x in re.findall(r"WBD_DIVERT_OPEN ifindex=(\d+) family=(\d+) lanes=(\d+) rx_handles=(\d+)",client)]
        rxstop=[tuple(map(int,x)) for x in re.findall(r"WBD_DIVERT_RX_STOP received=(\d+) batches=(\d+) borrowed=(\d+) released=(\d+) received_bytes=(\d+) waits=(\d+)",full_client)]
        txstop=[tuple(map(int,x)) for x in re.findall(r"WBD_DIVERT_TX_STOP copied=(\d+) copied_bytes=(\d+) calls=(\d+) uncertain=(\d+) uncertain_calls=(\d+)",full_client)]
        cand=list(re.finditer(r"WBD_WINDOWS_NORMAL_MBB_CANDIDATE_PROVEN owner=(\d+) port=(\d+) authenticated_health=(\d+) actual_rx_business=(\d+) carrier=divert",client))
        proven=list(re.finditer(r"WBD_WINDOWS_NORMAL_MBB_B_PROVEN owner=(\d+) actual_tx_data=(\d+) actual_tx_control_bytes=(\d+) actual_rx_business=(\d+) authenticated_post_switch_rx=1",client))
        promoted=list(re.finditer(r"WBD_WINDOWS_NORMAL_MBB_PROMOTED old_owner=(\d+) new_owner=(\d+) old_rx_alive=1 same_wintun=1 grace_ms=(\d+)",client))
        closed=list(re.finditer(r"WBD_WINDOWS_NORMAL_MBB_OLD_RX_RETIRED owner=(\d+) old_port=(\d+) native_rx_joined=1",client))
        physical_closed=list(re.finditer(r"WBD_H3357_DIVERT_RX_PORT_RETIRED port=(\d+)",client))
        actual_swaps=list(re.finditer(r"WBD_H3357_DIVERT_TX_PORT_PROMOTED old=(\d+) new=(\d+)",client))
        before_after=[]
        for i,(gen,port,grace,at) in enumerate(ready):
            retired_at=retired[i][2];next_at=ready[i+1][3] if i+1<len(ready) else 2**63-1
            # Same socket, no retry: actual sends after B publication whose
            # replies arrived while A RX retained; and actual sends after
            # physical A RX closure, before any subsequent promotion.
            during=[r for r in business["receipts"] if r["sent_unix_ms"]>at and r["received_unix_ms"]<retired_at]
            after=[r for r in business["receipts"] if r["sent_unix_ms"]>retired_at and r["received_unix_ms"]<next_at]
            before_after.append({"generation":gen,"echo_during_grace":len(during),"echo_after_exact_old_stop":len(after)})
        result.update(divert={"opened":opened,"adopt":adopt,"remove":remove,"tx_swap":txswap,
            "rx_stop":rxstop,"tx_stop":txstop,"candidate_proof":[m.group(0) for m in cand],
            "post_switch_proof":[m.group(0) for m in proven],"business":before_after})
        (out/"windows-timer-audit.json").write_text(json.dumps(result,indent=2))
        assert not rss and not changes and "WBD_DIVERT_FATAL" not in client,result
        assert len(opened)==TURNS+1 and len({x[0] for x in opened})==1 and all(x[2:]==(1,1) for x in opened),result
        assert adopt==[p for _,p in ports[1:]] and remove==[p for _,p in ports[:-1]],result
        assert txswap==[(ports[i][1],ports[i+1][1]) for i in range(TURNS)],result
        assert len(cand)==len(proven)==len(promoted)==len(closed)==len(actual_swaps)==len(physical_closed)==TURNS,result
        for i in range(TURNS):
            assert int(cand[i][1])==native[i][1] and int(cand[i][2])==ports[i+1][1],result
            assert int(cand[i][3])==1 or int(cand[i][4])>0,result
            assert int(proven[i][1])==native[i][1] and (int(proven[i][2])>0 or int(proven[i][3])>0),result
            assert cand[i].start()<actual_swaps[i].start()<promoted[i].start()<proven[i].start()<physical_closed[i].start()<closed[i].start(),result
        assert all(x["echo_during_grace"]>=20 and x["echo_after_exact_old_stop"]>=20 for x in before_after),result
        assert len(rxstop)==1 and rxstop[0][0]>0 and rxstop[0][2]==rxstop[0][3],result
        assert len(txstop)>=TURNS+1 and all(x[0]>0 and x[3:]==(0,0) for x in txstop),result
        assert result["os_applies"]==result["initial_ready"]==result["os_stops"]==1,result
        assert result["rx_stops"]==result["tx_stops"]==0,result
        assert client.count("WBD_WINDOWS_TIMER_ROTATION_REAUTHORIZE")==0,result
    assert result["server_promotions"]==TURNS and result["physical_path_events"]==0,result
    # The observation is independent of the strict legacy handshake-MSS
    # postcheck. Preserve the original gate and error; do not silently
    # trim generation logs or report a functional pass on stale receipts.
    assert business["missing"]==0 and not business["socket_errors"] and business["socket_accepted"]==business["sent"],result
    assert 150<=business["rtt_p50_ms"]<=500 and result["max_gap_ms"]<=100,result
    assert full_client.count("WBD_WINDOWS_CLIENT_READY")==1 and full_client.count("WBD_RECONNECT_RETRY")==0,result
    result["full_cooldown_promotions"]=full_client.count("WBD_WINDOWS_NORMAL_MBB_GENERATION_READY")
    result["full_cooldown_exact_retirements"]=full_client.count("WBD_WINDOWS_NORMAL_MBB_OLD_EXACT_STOP")
    samples=[json.loads(x) for x in (out/"h3363-native-memory.jsonl").read_text().splitlines()]
    assert len({x["pid"] for x in samples})==1 and sum(x["label"]=="cooldown_no_app" for x in samples)>=23,result
    result["memory_samples"]=len(samples)
    result["native_pid"]=samples[0]["pid"]
    vm=[json.loads(x) for x in (out/"h3363-native-vm-regions.jsonl").read_text().splitlines()]
    complete=[x for x in vm if x.get("complete")]
    result["vm_observation"]={"samples":len(vm),"complete":len(complete),
        "incomplete":len(vm)-len(complete),"same_pid":all(x["pid"]==result["native_pid"] for x in vm),
        "complete_by_phase":{label:sum(x["label"]==label for x in complete)
                             for label in ("business","pre_cooldown","cooldown_no_app","pre_owned_stop")}}
    result["memory_observation"]="COMPLETE_SAME_PID_BUSINESS_AND_COOLDOWN"
    result["continuity"]="PASS_ZERO_MISSING_SAME_SOCKET"
    result["strict_mss_postcheck"]="PENDING"
    (out/"windows-timer-audit.json").write_text(json.dumps(result,indent=2))
    mode={"normal":"normal","fixed":"fec-fixed","auto":"fec-auto"}[os.environ["WBD_WL_PUBLIC_MODE"]]
    try:
        result["server_authenticated_generations"]=verified_plan028_shared_manual_two_generation_v4_mss(client,server,1460,expected_sessions=(1,)+(2,)*TURNS,expected_mode=mode)
    except Exception as exc:
        result["strict_mss_postcheck"]="FAIL"
        result["strict_mss_error"]=repr(exc)
        (out/"windows-timer-audit.json").write_text(json.dumps(result,indent=2))
        raise
    result["strict_mss_postcheck"]="PASS"
    (out/"windows-timer-audit.json").write_text(json.dumps(result,indent=2))
    return result

def audit_game_slot(out,client,server):
    n=int(os.environ["WBD_WL_PUBLIC_MODE"][4])
    business=json.loads((out/"windows-timer-business.json").read_text())
    ready=[tuple(map(int,x)) for x in re.findall(r"WBD_WINDOWS_GAME_SINGLE_LANE_READY lane=(\d+) cycle=(\d+) old_port=(\d+) new_port=(\d+) unchanged_siblings=(\d+) grace_ms=(\d+) same_game_adapter=1 unix_ms=(\d+)",client)]
    retired=[tuple(map(int,x)) for x in re.findall(r"WBD_WINDOWS_GAME_SINGLE_LANE_OLD_STOP lane=(\d+) old_port=(\d+) unix_ms=(\d+)",client)]
    native=[tuple(map(int,x)) for x in re.findall(r"WBD_WINDOWS_GAME_SLOT_PROMOTED lane=(\d+) old_owner=(\d+) new_owner=(\d+) old_port=(\d+) new_port=(\d+) same_game_adapter=1 same_wintun=1",client)]
    native_retired=[tuple(map(int,x)) for x in re.findall(r"WBD_WINDOWS_GAME_SLOT_OLD_RX_RETIRED lane=(\d+) owner=(\d+) old_port=(\d+) native_rx_joined=1",client)]
    remote=[tuple(map(int,x)) for x in re.findall(r"V4_PUBLIC_GAME_SINGLE_LANE_READY role=server lane=(\d+) rotation=(\d+) client_port=(\d+) server_port=(\d+) same_game_adapter=1 sibling_lane_restarts=0 original_TLS=1 Rust_M4=1",server)]
    initial=[tuple(map(int,x)) for x in re.findall(r"V4_PUBLIC_GAME_GROUP_LANE_READY role=server lanes="+str(n)+r" lane=(\d+) client_port=(\d+) server_port=(\d+) protected_TLS=1 original_Rust_M4=1 grouped_commit=1",server)]
    changes=[tuple(map(int,x)) for x in re.findall(r"WBD_XDP_RX_PORT_CHANGE port=(\d+) add=(\d+) same_program_umem=1",client)]
    rss=[tuple(map(int,x)) for x in re.findall(r"WBD_XDP_RX_READY ifindex=(\d+) queues=(\d+) port=(\d+) ports=(\d+) slots_per_queue=",client)]
    arms=[tuple(map(int,x)) for x in re.findall(r"WBD_WINDOWS_TIMER_ROTATION_ARMED min_ms=(\d+) max_ms=(\d+) actual_delay_ms=(\d+) scope=game_slot unix_ms=(\d+)",client)]
    dues=[int(x) for x in re.findall(r"WBD_WINDOWS_TIMER_ROTATION_DUE scope=game_slot unix_ms=(\d+)",client)]
    result={"scope":"WINDOWS_GAME_SHARED_SLOT","lanes":n,"ready":ready,"retired":retired,
      "native_promotions":native,"native_retired":native_retired,"server":remote,"initial_server_lanes":initial,
      "changes":changes,"rss":rss,"armed":arms,"due_unix_ms":dues,
      "os_applies":client.count("WBD_WINDOWS_GAME_NATIVE_APPLIED"),"os_stops":client.count("WBD_WINDOWS_GAME_NATIVE_DISCONNECTED"),
      "rx_stops":client.count("WBD_XDP_RX_STOP "),"tx_stops":client.count("WBD_XDP_TX_STOP "),
      "group_ready":server.count("V4_ORIGINAL_GO_GAME_NATIVE_READY role=server"),
      "initial_ready":client.count("WBD_WINDOWS_CLIENT_READY"),"physical_path_events":client.count("WBD_WINDOWS_NATIVE_PATH_REAUTHORIZE"),
      "missing":business["missing"],"max_gap_ms":business["max_successful_receive_gap_ms"]}
    (out/"windows-timer-audit.json").write_text(json.dumps(result,indent=2))
    assert len(ready)==len(retired)==len(native)==len(native_retired)==len(remote)==4,result
    assert len(initial)==n and sorted(x[0] for x in initial)==list(range(1,n+1)),result
    current={lane:port for lane,port,peer in initial if peer==443}
    assert len(current)==n and len(set(current.values()))==n,result
    for k,(lane,cycle,old,new,siblings,grace,at) in enumerate(ready):
        assert lane==k%n+1 and cycle==k+1 and siblings==n-1 and 10000<=grace<=20000,result
        assert current[lane]==old and new not in current.values(),result
        current[lane]=new
        assert remote[k]==(lane,k//n+1,new,443),result
        assert native[k][0]==lane and native[k][3:]==(old,new),result
        assert native_retired[k]==(lane,native[k][1],old),result
        assert retired[k][:2]==(lane,old) and grace-500<=retired[k][2]-at<=grace+5000,result
    assert changes==[p for row in ready for p in ((row[3],1),(row[2],0))],result
    assert len(rss)==1 and rss[0][1]==1 and rss[0][3]==n,result
    assert result["os_applies"]==result["os_stops"]==result["rx_stops"]==result["tx_stops"]==result["group_ready"]==result["initial_ready"]==1,result
    assert not result["physical_path_events"] and len(arms)>=5 and len(dues)==4,result
    assert all(lo==30000 and hi==35000 and lo<=d<=hi for lo,hi,d,_ in arms),result
    assert all(-1<=due-(arm[3]+arm[2])<=2000 for due,arm in zip(dues,arms)),result
    assert business["missing"]==0 and not business["socket_errors"] and business["socket_accepted"]==business["sent"],result
    assert 350<=business["rtt_p50_ms"]<=500 and result["max_gap_ms"]<=100,result
    result["continuity"]="PASS_ZERO_MISSING_SAME_SOCKET"
    (out/"windows-timer-audit.json").write_text(json.dumps(result,indent=2))
    return result


def audit_candidate_failure(out,client,server):
    b=json.loads((out/"windows-timer-business.json").read_text())
    game=os.environ["WBD_WL_PUBLIC_MODE"].startswith("game")
    fail="WBD_WINDOWS_GAME_SINGLE_LANE_RETRY" if game else "WBD_WINDOWS_NORMAL_MBB_CANDIDATE_FAILED fatal=false"
    ready="WBD_WINDOWS_GAME_SINGLE_LANE_READY" if game else "WBD_WINDOWS_NORMAL_MBB_GENERATION_READY"
    lines=client.splitlines()
    assert client.count(fail)==1 and client.count(ready)==1
    fi=next(i for i,x in enumerate(lines) if fail in x)
    ri=next(i for i,x in enumerate(lines) if ready in x)
    due=[i for i,x in enumerate(lines) if "WBD_WINDOWS_TIMER_ROTATION_DUE" in x]
    assert len(due)==2 and due[0]<fi<due[1]<ri
    changes=[(int(p),int(a)) for p,a in re.findall(r"WBD_XDP_RX_PORT_CHANGE port=(\d+) add=(\d+) same_program_umem=1",client)]
    assert len(changes)==4 and changes[0][1]==1 and changes[1]==(changes[0][0],0) and changes[2][1]==1 and changes[2][0]!=changes[0][0] and changes[3][1]==0,changes
    assert client.count("WBD_WINDOWS_CLIENT_READY")==1 and client.count("WBD_XDP_RX_STOP ")==1 and client.count("WBD_XDP_TX_STOP ")==1
    old=changes[3][0];new=changes[2][0];failed=changes[0][0]
    if game:
        assert client.count("WBD_WINDOWS_GAME_NATIVE_APPLIED")==1 and client.count("WBD_WINDOWS_GAME_NATIVE_DISCONNECTED")==1
        assert client.count("WBD_WINDOWS_GAME_SLOT_PROMOTED")==1
        assert server.count("V4_PUBLIC_GAME_SINGLE_LANE_READY role=server")==1
        assert re.search(r"V4_PUBLIC_GAME_SINGLE_LANE_READY role=server .*client_port="+str(new)+r" server_port=443",server)
    else:
        assert client.count("WBD_WINDOWS_NATIVE_APPLIED_V1")==1 and client.count("WBD_WINDOWS_NATIVE_DISCONNECTED_V1")==1
        assert server.count("source=authenticated_client_native_Health old_route_promoted=1")==1
    def packets(v):
        if isinstance(v,dict):return max([int(v.get("packets",0))]+[packets(x) for x in v.values()])
        if isinstance(v,list):return max([0]+[packets(x) for x in v])
        return 0
    drops=packets(json.loads((out/"windows-timer-candidate-drop.json").read_text()))
    assert drops>0
    assert b["candidate_failure_seen"] and b["missing"]==0 and not b["socket_errors"] and b["sent"]==b["socket_accepted"]
    assert b["max_successful_receive_gap_ms"]<1000
    t=b["candidate_failure_elapsed_s"]*1000
    receipts=b["receipts"]
    assert sum(1 for r in receipts if t-10000<r["elapsed_ms"]<t)>100
    assert sum(1 for r in receipts if t<r["elapsed_ms"]<t+10000)>100
    result={"result":"PASS_REAL_COLD_SYNACK_FAILURE_KEEP_OLD_NEXT_PERIOD","scope":b["scope"],"old_port":old,"failed_port":failed,"new_port":new,"synack_drops":drops,"missing":b["missing"],"sent":b["sent"],"max_gap_ms":b["max_successful_receive_gap_ms"],"candidate_failure_elapsed_s":b["candidate_failure_elapsed_s"],"same_native_owner":True,"two_timer_turns":True}
    (out/"windows-timer-audit.json").write_text(json.dumps(result,indent=2))
    print("WINXDP_CANDIDATE_FAILURE_PASS "+json.dumps(result),flush=True)
    return result

if __name__=="__main__":echo()
