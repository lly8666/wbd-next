"""Real Windows client and Winsock application. WSL transports test routing only."""
import os,sys,time,json,pathlib,subprocess,socket,threading,hashlib
from m0_h2442_tcp import sink
from m0_h2455_segments import collect,windows_readers
H2455=os.environ.get("WBD_H2455_SEGMENTS")=="windows"
from m0_wl_native_resource_sampler import sample_windows_original_process
ROOT=pathlib.Path.cwd();OUT=ROOT/"h2442-out";OUT.mkdir(exist_ok=True)
BIN=ROOT/"result/wl-public"
CASES=json.loads((ROOT/"tools/m0_h2442_matrix.json").read_text())
DIAG=os.environ.get("WBD_H2450_RX_DIAG")=="1"
if DIAG:
    CASES=[dict(CASES[0],isolate=iso,rcvbuf=buf) for iso,buf in [(False,0),(True,0),(True,16777216),(True,0),(False,0)]]
H2452=os.environ.get("WBD_H2452_RATE")
if H2452:
    target=int(H2452)
    assert target in (400,600)
    CASES=[dict(CASES[0],budget=target,rate=target,isolate=False,rcvbuf=b) for b in (0,67108864,67108864,0)]
DIRECT={-5:(0,0),-4:(200,0),-3:(200,67108864),-2:(200,67108864),-1:(200,0)} if H2452 else {-2:(0,0),-1:(200,0)}
SECONDS=60 if H2452 else 35
DIRECT_SECONDS=60 if H2452 else 25
H2453=os.environ.get("WBD_H2453_PACING")=="1"
DIRECT_RATES={}
if H2453:
    assert H2452
    rates=(250,400,600,250)
    CASES=[dict(CASES[0],budget=rate,rate=rate,isolate=False,rcvbuf=67108864) for rate in rates]
    DIRECT={-5:(0,0),**{i:(200,67108864) for i in (-4,-3,-2,-1)}}
    DIRECT_RATES=dict(zip((-4,-3,-2,-1),rates))
if os.environ.get("WBD_H2458_TARGETED")=="1":
    CASES=[dict(CASES[0],budget=rate,rate=rate,isolate=False,rcvbuf=67108864) for rate in (250,600,250)]
    DIRECT={-5:(0,0),-2:(200,67108864)}
    DIRECT_RATES={-2:600}

CROSS_CLEAN=os.environ.get("WBD_H2817_CROSS_CLEAN")=="1"
CROSS_GE10=os.environ.get("WBD_H2817_CROSS_GE10")=="1"
CROSS_PAIR=os.environ.get("WBD_H2817_CROSS_PAIR")=="1"
CAL_SEQ=1<<62
if CROSS_CLEAN:
    CASES=[dict(CASES[0],loss=10 if CROSS_GE10 else 0,profile=6,rate=0)]
    if CROSS_PAIR:CASES=[dict(CASES[0],direction=d) for d in ("up","down")]
    SECONDS=35

def wpath(p):
    p=p.resolve();return "/mnt/"+p.drive[0].lower()+"/"+"/".join(p.relative_to(p.anchor).parts)
def wsl(*a,timeout=30):
    p=subprocess.run(["wsl.exe","-d","Ubuntu","-u","root","--exec",*map(str,a)],capture_output=True,text=True,timeout=timeout)
    if p.returncode:raise RuntimeError((p.stderr+p.stdout)[-600:])
    return p.stdout.strip()
def read(p):return json.loads(p.read_text(encoding="utf-8-sig"))
def save(p,d):p.write_text(json.dumps(d,indent=2)+"\n")
def control(role,path,body=None):
    p=ROOT/"h2228-peer"/(role+".json")
    relay=ROOT/"h2228-peer/relay.json"
    # Reuse same authorized private control transport from the gateway.
    code="import json,sys,http.client; p=json.load(open(sys.argv[1])); r=json.load(open(sys.argv[2])); c=http.client.HTTPConnection(p['tail_ip'],18727,timeout=75); c.request('GET' if sys.argv[3]=='/snapshot' else 'POST',sys.argv[3],None if sys.argv[3]=='/snapshot' else sys.argv[4],{'X-H2228-Token':r['control_token'],'Content-Type':'application/json'}); s=c.getresponse(); b=s.read(); assert s.status==200,(s.status,b[:500]);print(b.decode())"
    return json.loads(wsl("python3","-c",code,wpath(p),wpath(relay),path,json.dumps(body or {}),timeout=85))
def shape(loss,delay,model="iid"):
    return control("relay","/impair",{"loss_pct":loss,"delay_ms":delay,"model":model})

def post_ready_shape(row,ge10):
    # Use the already-running business echo service, but disjoint sequences
    # on one calibration socket. Start from the unshaped post-READY session.
    import statistics,struct
    receipt=row["calibration"]={"post_ready":True}
    if ge10:receipt.update(target_total_rtt_ms=400,tolerance_ms=35)
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as sock:
        sock.bind(("10.66.0.2",0));sock.connect(("192.0.2.2",5403));sock.settimeout(2)
        receipt["source"]=sock.getsockname()
        def p50(first):
            rtt=[]
            for seq in range(first,first+21):
                wire=struct.pack("!Q",seq)+b"x"*120
                start=time.perf_counter()
                assert sock.send(wire)==len(wire)
                assert sock.recv(2048)==wire
                rtt.append(1000*(time.perf_counter()-start))
            return {"p50_ms":statistics.median(rtt),"seq_range":[first,first+20],"samples":len(rtt)}
        receipt["unshaped"]=p50(CAL_SEQ)
        if not ge10:return shape(0,0)
        delay=round((400-receipt["unshaped"]["p50_ms"])/2)
        assert 1<=delay<=200,receipt
        receipt["one_way_added_ms"]=delay
        receipt["delay_only_shape"]=shape(0,delay)
        receipt["delay_only"]=p50(CAL_SEQ+21)
        assert abs(receipt["delay_only"]["p50_ms"]-400)<=receipt["tolerance_ms"],receipt
    return shape(10,delay,"burst")

def relay_qdisc_delta(before,after):
    deltas={}
    for role,iface in (("client","rcli0"),("server","rsrv0")):
        qa,qb=[next(q for q in shot[role]["qdisc"] if q["kind"]=="netem") for shot in (before,after)]
        assert qa["handle"]==qb["handle"] and qa["options"]==qb["options"],(role,qa,qb)
        packets=qb["packets"]-qa["packets"];drops=qb["drops"]-qa["drops"]
        deltas[iface]={"forwarded":packets,"dropped":drops,
            "observed_drop_pct":100*drops/(packets+drops) if packets+drops>0 else None}
    return deltas

def calibrated_udp_pair(row,receiver,pair):
    result=row["udp"]; cal=row["calibration"]
    phases=[cal[k] for k in ("unshaped","delay_only") if k in cal]
    sent_ranges=[phase["seq_range"] for phase in phases]
    n=sum(phase["samples"] for phase in phases)
    joined={**result,"sent":result["sent"]+n,"received":result["received"]+n,
        "sent_ranges":result["sent_ranges"]+sent_ranges,"received_ranges":result["received_ranges"]+sent_ranges}
    total=pair(joined,receiver)
    peers_ok={tuple(p) for p in receiver["peers"]}=={tuple(result["local"]),tuple(cal["source"])}
    row["udp_calibration_and_business"]={**total,"observed_peers_match":peers_ok}
    business_origin=receiver.copy()
    for rkey,ckey in (("seen_ranges","count"),("echoed_ranges","echoed")):
        rr=[[a,min(b,CAL_SEQ-1)] for a,b in receiver[rkey] if a<CAL_SEQ]
        business_origin[rkey]=rr
        business_origin[ckey]=sum(b-a+1 for a,b in rr)
    return pair(result,business_origin),total["exact_sequence_accounting"] and peers_ok

def ps(code):
    p=subprocess.run(["pwsh","-NoProfile","-NonInteractive","-Command","$ErrorActionPreference='Stop'; "+code],capture_output=True,text=True,timeout=15)
    if p.returncode:raise RuntimeError(p.stderr.strip())
    return p.stdout.strip()
def route_for(host):
    return json.loads(ps("Find-NetRoute -RemoteIPAddress '"+host+"' | Where-Object {$_.DestinationPrefix} | Select-Object -First 1 InterfaceIndex,InterfaceAlias,DestinationPrefix,NextHop,RouteMetric | ConvertTo-Json -Compress"))
def direct_peers():
    import ipaddress
    roles={role:read(ROOT/"h2228-peer"/(role+".json"))["tail_ip"] for role in ("relay","server")}
    for role,peer in roles.items():
        wsl("tailscale","ping","--c=5","--timeout=3s",peer,timeout=22)
    st=json.loads(wsl("tailscale","status","--json",timeout=8))
    out=[]
    for role,peer in roles.items():
        p=next(x for x in st["Peer"].values() if peer in x.get("TailscaleIPs",[]))
        endpoint=p.get("CurAddr","")
        if not endpoint:raise RuntimeError("no direct Tailscale endpoint for "+role)
        host=str(ipaddress.IPv4Address(endpoint.rsplit(":",1)[0]))
        out.append({"role":role,"endpoint":endpoint,"host":host,"route":route_for(host),"rx_bytes":p.get("RxBytes"),"tx_bytes":p.get("TxBytes")})
    return out
def pin_underlay(d,owned):
    rows=direct_peers()
    save(d/"underlay-before.json",rows)
    for row in rows:
        host=row["host"];r=row["route"];prefix=host+"/32"
        if r["DestinationPrefix"]==prefix:continue
        if r["InterfaceAlias"]=="WBDH2442":raise RuntimeError("underlay already captured before Apply")
        idx=int(r["InterfaceIndex"]);hop=r["NextHop"]
        ps(f"New-NetRoute -DestinationPrefix '{prefix}' -InterfaceIndex {idx} -NextHop '{hop}' -RouteMetric 1 -PolicyStore ActiveStore | Out-Null")
        owned.append((prefix,idx,hop))
    save(d/"underlay-pins.json",owned)
    rows=direct_peers()
    save(d/"underlay-pinned.json",rows)
    if any(r["route"]["DestinationPrefix"]!=r["host"]+"/32" for r in rows):raise RuntimeError("direct endpoint changed before Apply")
    return {r["role"]:r["route"]["InterfaceIndex"] for r in rows}
def check_underlay(d,expected):
    rows=direct_peers()
    save(d/"underlay-after-apply.json",rows)
    if any(r["route"]["InterfaceIndex"]!=expected[r["role"]] or r["route"]["DestinationPrefix"]!=r["host"]+"/32" for r in rows):
        raise RuntimeError("Tailscale direct endpoint not on pinned physical path after Apply")
    print("H2448_UNDERLAY_AFTER_APPLY "+json.dumps(rows),flush=True)
def unpin_underlay(owned):
    for prefix,idx,hop in reversed(owned):
        ps(f"Remove-NetRoute -DestinationPrefix '{prefix}' -InterfaceIndex {idx} -NextHop '{hop}' -PolicyStore ActiveStore -Confirm:$false")
def add_fixture_route(prefix,idx,hop,owned):
    ps(f"New-NetRoute -DestinationPrefix '{prefix}' -InterfaceIndex {idx} -NextHop '{hop}' -RouteMetric 1 -PolicyStore ActiveStore | Out-Null")
    owned.append((prefix,idx,hop))
def isolate_background(d,physical,owned):
    # Diagnostic only: the two actual benchmark destinations still use the
    # original native Wintun. More-specific physical routes keep unrelated
    # hosted-runner traffic out of this isolated experiment.
    for host in ("192.0.2.2","10.66.0.1"):
        r=route_for(host)
        if r["InterfaceAlias"]!="WBDH2442":raise RuntimeError("benchmark destination not on Wintun before isolation")
        if r["DestinationPrefix"]!=host+"/32":
            add_fixture_route(host+"/32",int(r["InterfaceIndex"]),r["NextHop"],owned)
    for prefix in ("0.0.0.0/2","64.0.0.0/2","128.0.0.0/2","192.0.0.0/2"):
        add_fixture_route(prefix,int(physical["InterfaceIndex"]),physical["NextHop"],owned)
    check={h:route_for(h) for h in ("192.0.2.2","10.66.0.1","8.8.8.8")}
    save(d/"isolated-route-check.json",check)
    if any(check[h]["InterfaceAlias"]!="WBDH2442" for h in ("192.0.2.2","10.66.0.1")) or check["8.8.8.8"]["InterfaceIndex"]!=physical["InterfaceIndex"]:
        raise RuntimeError("fixture isolation route selection mismatch")
def sample_connected(d,workers):
    def sample_worker():
        t=time.monotonic()
        for delay in ((2,12,30,45) if os.environ.get("WBD_H2458_TARGETED")=="1" else (12,30,45) if H2452 else (12,22)):
            time.sleep(max(0,t+delay-time.monotonic()))
            try:
                if H2455:
                    row=collect(d,str(delay),windows_readers(ROOT,wsl,wpath,ps,control))
                    data=row["server"]["value"]
                else:data=control("server","/sample")
                save(d/("active-server-"+str(delay)+".json"),data)
                print("H2450_ACTIVE_SS "+json.dumps({"delay":delay,"ss":data.get("ss","")}),flush=True)
            except Exception as e:save(d/("active-server-"+str(delay)+".json"),{"error":repr(e)})
    worker=threading.Thread(target=sample_worker,daemon=True);workers.append(worker);worker.start()
def probe():
    t=time.monotonic()+55
    while time.monotonic()<t:
        try:c=socket.create_connection(("10.66.0.1",45901),timeout=2,source_address=("10.66.0.2",0));break
        except OSError:time.sleep(.2)
    else:raise RuntimeError("Windows TCP cold probe not connected")
    with c:
        c.settimeout(10);c.sendall(b"R");assert c.recv(1)==b"S";c.sendall(b"T");assert c.recv(1)==b"U"
def case(i):
    d=OUT/("case-"+str(i));d.mkdir(exist_ok=False)
    shape(0,0);control("server","/start",{"case":i})
    p=None;worker=None;event=threading.Event();f=None;owned=[];isolated=[];samples=[]
    result={"case":i,"status":"INCOMPLETE"}
    try:
        if i<0:
            delay,buf=DIRECT[i]
            if delay:shape(0,delay)
            access=read(ROOT/"h2228-peer/client.json")["windows_access_ip"]
            result.update(sink("10.248.82.2",5202,access,DIRECT_SECONDS,rcvbuf=buf,connected=(lambda:sample_connected(d,samples)) if H2452 else None))
            if H2452:result["added_rtt_ms"]=delay*2
            if H2453:result["direct_requested_pacing_mbps"]=DIRECT_RATES.get(i,0)
        else:
            c=CASES[i];prof=c["profile"]
            route=d/"route-key.hex";route.write_text(hashlib.sha256(("H2442-TEST-ONLY/"+os.environ["GITHUB_RUN_ID"]+"/"+os.environ["GITHUB_SHA"]).encode()).hexdigest()+"\n")
            args=[str(BIN/"wbd-client-embedded.exe"),"--native-v4-product","--control-stdin","--server-ip","10.248.82.2","--server-port","443","--source-port",str(41031+2*i),"--server-name","wbd-h2228.example.test","--route-key-hex-file",str(route),"--tls-ca-pem",str(ROOT/"h2228-server-ready/cert.pem"),"--username","bench","--password","H2442-ONLY","--tunnel-id","102030405060708090a0b0c0d0e0f001","--installation-id","445566778899aabbccddeeff00112233","--lease4","10.66.0.2/32","--adapter","WBDH2442","--state-path",str(d/"owned-wal.json"),"--mtu","1160","--lanes","1","--fec-mode","fixed" if prof>=0 else "off","--fec-parity","4" if prof>=0 else "0","--fec.mode","fixed" if prof>=0 else "off","--fec.profile",["light","mild","medium","balanced","high","strong","maximum"][max(0,prof)],"--route-mode","all","--outer-repair","on"]
            physical=route_for("192.0.2.2") if DIAG or CROSS_CLEAN else None
            expected=pin_underlay(d,owned)
            env=None
            if CROSS_CLEAN:
                from concurrent.futures import ThreadPoolExecutor
                from m0_winxdp_pressure_tcp import client as tcp_client
                os.environ.update(WBD_W3_STRESS_UDP_PPS="100",WBD_W3_STRESS_UDP_SIZE="128")
                from m0_dual_tcp_lane_stress_udp import client as udp_client,pair as udp_pair
                gw=read(OUT/"windows-access.json")
                path=route_for("10.248.82.2")
                assert path["InterfaceIndex"]==gw["index"] and path["NextHop"]==gw["guest"],path
                result["windows_underlay_route"]=path
                for prefix in ("0.0.0.0/2","64.0.0.0/2","128.0.0.0/2","192.0.0.0/2"):
                    add_fixture_route(prefix,int(physical["InterfaceIndex"]),physical["NextHop"],isolated)
                env=dict(os.environ,WBD_M0_ARCH_WIN="w1q",WBD_FEC_MAX_PIPELINE="2",WBD_M0_DUAL_RUST_TCP="1")
                assert not env.get("WBD_PLAN024_NATIVE_VERIFIED_GUEST_MAC")
            f=(d/"client.log").open("w");p=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=f,stderr=subprocess.STDOUT,text=True,cwd=BIN,env=env)
            worker=threading.Thread(target=sample_windows_original_process,args=(p,d/"windows-cpu.jsonl",event),daemon=True);worker.start()
            t=time.monotonic()+30
            while "WBD_WINDOWS_CLIENT_READY" not in (d/"client.log").read_text(errors="replace"):
                if p.poll() is not None or time.monotonic()>t:raise RuntimeError("actual Windows native READY absent")
                time.sleep(.2)
            check_underlay(d,expected)
            if CROSS_CLEAN:
                idx=int(ps("(Get-NetAdapter -Name WBDH2442).InterfaceIndex"))
                for target in ("192.0.2.2","10.66.0.1"):
                    add_fixture_route(target+"/32",idx,"0.0.0.0",isolated)
                    assert route_for(target)["InterfaceIndex"]==idx
                assert route_for("10.248.82.2")["NextHop"]==gw["guest"]
            elif DIAG and c['isolate']:isolate_background(d,physical,isolated)
            probe()
            print("H2448_NATIVE_COLD_PROBE_PASS case="+str(i),flush=True)
            if CROSS_PAIR:
                saved_shape=post_ready_shape(result,False)
            elif CROSS_GE10:
                saved_shape=post_ready_shape(result,True)
                assert saved_shape["loss_model"]=="burst" and saved_shape["loss_target_pct"]==10
                assert saved_shape["one_way_added_delay_ms"]==result["calibration"]["one_way_added_ms"]
            else:saved_shape=shape(0,0) if CROSS_CLEAN else shape(c["loss"],200)
            save(d/"shape.json",saved_shape)
            if CROSS_CLEAN:
                if not CROSS_GE10:assert saved_shape["loss_target_pct"]==saved_shape["one_way_added_delay_ms"]==0
                assert saved_shape["apply_to"]=="RELAY_ROUTER_ONLY_EGRESS_BOTH_DIRECTIONS"
                result["relay_before"]=control("relay","/snapshot")
            time.sleep(1)
            origin_route=route_for("192.0.2.2")
            save(d/"origin-route.json",origin_route)
            print("H2449_ORIGIN_ROUTE "+json.dumps(origin_route),flush=True)
            if CROSS_CLEAN:
                with ThreadPoolExecutor(2) as pool:
                    udp=pool.submit(udp_client,"192.0.2.2","10.66.0.2",5403,SECONDS)
                    result.update(tcp_client("192.0.2.2",5400,"10.66.0.2",SECONDS,
                        {"rate":0,"streams":1,"direction":c.get("direction","down"),"rcvbuf":0},None))
                    result["udp"]=udp.result()
                result["relay_after"]=control("relay","/snapshot")
                if CROSS_PAIR:
                    result["relay_clean"]=relay_qdisc_delta(result["relay_before"],result["relay_after"])
                    assert all(x["forwarded"]>0 and x["dropped"]==0 for x in result["relay_clean"].values()),result["relay_clean"]
                elif CROSS_GE10:
                    result["relay_ge10"]=relay_qdisc_delta(result["relay_before"],result["relay_after"])
                    assert all(x["forwarded"]>0 and x["dropped"]>0 for x in result["relay_ge10"].values()),result["relay_ge10"]
            else:result.update(sink("192.0.2.2",5400,"10.66.0.2",SECONDS,rcvbuf=c.get("rcvbuf",0),connected=(lambda:sample_connected(d,samples)) if DIAG or H2452 else None))
            result.update(c)
        result["status"]="RECEIVED" if result["end"]=="eof" else "INCOMPLETE"
    except Exception as e:result["error"]=repr(e)
    finally:
        if H2455:
            collect(d,"preclear",windows_readers(ROOT,wsl,wpath,ps,control))
        # Clean link before owned Stop, never kill as success.
        try:shape(0,0)
        except Exception as e:result["shape_clear_error"]=repr(e)
        for sample in samples:sample.join(3)
        try:unpin_underlay(isolated)
        except Exception as e:result['isolation_cleanup_error']=repr(e)
        if p:
            if p.poll() is None:
                try:p.stdin.write("stop\n");p.stdin.flush();p.wait(25)
                except Exception:p.terminate();p.wait(8)
            event.set()
            if worker:worker.join(5)
            if f:f.close()
            cl=(d/"client.log").read_text(errors="replace")
            result.update(client_stop=p.returncode==0 and "WBD_WINDOWS_NATIVE_DISCONNECTED_V1" in cl,client_ready="WBD_WINDOWS_CLIENT_READY" in cl,client_panic="panicked at" in cl)
            if CROSS_CLEAN:
                result["winxdp_w1q"]=all(m in cl for m in ("WBD_XDP_COLD_OWNER_READY",
                    "WBD_M0_ARCH_WIN_OWNER mode=w1q single_bidirectional_worker=1","WBD_XDP_RX_STOP","WBD_XDP_TX_STOP"))
                result["fixed_p2"]="WBD_FEC_MAX_PIPELINE_START depth=2" in cl and "WBD_FEC_MAX_PIPELINE_STOP depth=2" in cl
                result["w1q_extra_ready_read"]="WBD_M0_ARCH_WIN_RX_EXTRA mode=w1q ready_after_full=1" in cl
                if CROSS_PAIR:result["fixed6"]="WBD_WINDOWS_FEC2_INSTALLED mode=fec-fixed profile=6 " in cl
            (d/"route-key.hex").unlink(missing_ok=True)
        try:result["server"]=control("server","/stop")
        except Exception as e:result["server_error"]=repr(e)
        try:unpin_underlay(owned)
        except Exception as e:result["underlay_cleanup_error"]=repr(e)
        src=result.get("server",{}).get("source") or {}
        if CROSS_CLEAN and (i==0 or CROSS_PAIR and i>=0):
            sr=result.get("server",{})
            matched_udp=False
            if result.get("udp") and sr.get("udp"):
                if CROSS_GE10 or CROSS_PAIR:result["udp_pair"],matched_udp=calibrated_udp_pair(result,sr["udp"],udp_pair)
                else:
                    result["udp_pair"]=udp_pair(result["udp"],sr["udp"])
                    matched_udp=result["udp_pair"]["same_origin_socket"]
            cflow=(result.get("flows") or [{}])[0];sflow=(src.get("flows") or [{}])[0]
            up=CASES[i].get("direction","down")=="up"
            tx,rx=(cflow,sflow) if up else (sflow,cflow)
            exact=bool(tx.get("sent")) and tx.get("sent")==rx.get("received") and tx.get("tx_sha256")==rx.get("rx_sha256") and all(
                f.get("rx_end")=="eof" and not f.get("errors") for f in (cflow,sflow))
            if CROSS_PAIR:
                result["tcp_goodput_mbps"]=(src if up else result).get("rx_mbps")
                exact=exact and rx.get("sent")==tx.get("received")==0 and tx.get("rx_sha256")==rx.get("tx_sha256")
                exact=exact and tx.get("tx_end")=="deadline" and rx.get("tx_end")=="inactive" and bool(result["tcp_goodput_mbps"])
                exact=exact and result.get("fixed6") and sr.get("fixed6") and result.get("relay_clean")
            accounting=result.get("udp_pair",{})
            attained=(exact and result.get("udp",{}).get("offer_qualified") and result.get("udp",{}).get("received",0)>0
                and accounting.get("exact_sequence_accounting") and matched_udp
                and (not CROSS_GE10 or result.get("relay_ge10"))
                and all(result.get(k) for k in ("winxdp_w1q","fixed_p2","client_stop","relay_before","relay_after"))
                and all(sr.get(k) for k in ("l4_exact","fixed_p2","owner_stop")) and not sr.get("panic")
                and not any(result.get(k) for k in ("error","isolation_cleanup_error","underlay_cleanup_error","shape_clear_error","client_panic")))
            result["status"]="MEASURED_EXACT" if attained else "INCOMPLETE"
        elif not result.get("underlay_cleanup_error") and not result.get("isolation_cleanup_error") and result["status"]=="RECEIVED" and result.get("bytes")==src.get("bytes") and src.get("end")=="deadline" and (i<0 or (result.get("client_stop") and result.get("client_ready") and not result.get("client_panic") and result["server"].get("proxy_accept") and result["server"].get("proxy_pacing") and result["server"].get("stop") and not result["server"].get("panic"))):result["status"]="MEASURED_EXACT"
        else:result["status"]="INCOMPLETE"
        save(d/"result.json",result);print("H2442_CASE "+json.dumps(result),flush=True)
    return result
def finish(rows,status):
    save(OUT/"summary.json",{"source_sha":os.environ["GITHUB_SHA"],"run_id":os.environ["GITHUB_RUN_ID"],"real_three_runner_l3_relay":True,"all_three_distinct_native_machines":True,"windows_native_client":True,"streams":1,"status":status,"rows":rows})
    control("server","/finish")
if __name__=="__main__":
    action=sys.argv[1]
    if action=="cross-clean":
        assert CROSS_CLEAN
        if CROSS_PAIR:rows=[case(i) for i in range(len(CASES))]
        else:
            rows=[case(-2)]
            save(OUT/"baseline.json",rows)
            rows.append(case(0))
        exact=all(x["status"]=="MEASURED_EXACT" for x in rows)
        scope="CLEAN_DIRECTION_PAIR" if CROSS_PAIR else "GE10_STEADY_PREFLIGHT" if CROSS_GE10 else "CLEAN_PREFLIGHT"
        finish(rows,scope+("_EXACT" if exact else "_INCOMPLETE"))
        if not exact:raise SystemExit(2)
    elif action=="baseline":
        if H2452:
            rows=[]
            for i in DIRECT:
                rows.append(case(i));save(OUT/"baseline.json",rows)
        else:
            a=case(-2);b=case(-1);save(OUT/"baseline.json",[a,b])
    elif action=="smoke":
        base=read(OUT/"baseline.json")
        if not H2452 and (base[0]["status"]!="MEASURED_EXACT" or base[0].get("rx_mbps",0)<285):
            # Still perform the clean native probe; do not interpret unqualified capacity as performance.
            x=case(0);save(OUT/"smoke.json",x)
            finish(base+[x],"INFRA_CAPACITY_UNQUALIFIED");raise SystemExit("direct routed capacity <285Mbps or incomplete")
        x=case(0);save(OUT/"smoke.json",x)
        if not H2452 and x["status"]!="MEASURED_EXACT":
            finish(base+[x],"NATIVE_SMOKE_FAILED");raise SystemExit(2)
    elif action=="matrix":
        base=read(OUT/"baseline.json");rows=[read(OUT/"smoke.json")]
        for i,c in enumerate(CASES[1:],1):
            if not H2452 and c["budget"]==600 and base[0].get("rx_mbps",0)<570:continue
            rows.append(case(i));save(OUT/"matrix-progress.json",rows)
        if H2452:
            complete=len(rows)==len(CASES) and all(r["status"]=="MEASURED_EXACT" for r in base+rows)
            capacity=base[0]["status"]=="MEASURED_EXACT" and base[0].get("rx_mbps",0)>=(600 if H2453 else int(H2452))
            finish(base+rows,("PACING_DIAGNOSTIC_COMPLETE" if complete else "PACING_DIAGNOSTIC_INCOMPLETE") if H2453 else ("DIAGNOSTIC_COMPLETE" if complete and capacity else "DIAGNOSTIC_INCOMPLETE_OR_CAPACITY_LIMITED"))
            if not complete:raise SystemExit(2)
        else:finish(base+rows,"MEASURED_ALL" if len(rows)==len(CASES) and all(r["status"]=="MEASURED_EXACT" for r in rows) else "PARTIAL_OR_CAPACITY_LIMITED")
