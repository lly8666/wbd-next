#!/usr/bin/env python3
"""Isolated Windows-to-WSL Game Fixed6 IID measurement, not product code."""
import array, ipaddress, json, math, os, pathlib, re, socket, struct, subprocess, sys, time
from m0_udp_up_capacity import SIZE, PADDING, routed_upload

LINE=50_000_000
LOSS=(1,5,10,30)
RATE={"game2-fec":5_000_000,"game4-fec":3_000_000}
WARMUP=10
STEADY=60
SECONDS=WARMUP+STEADY
TAIL=12
DELAY_MS=300
DEVS=("l4router0","eth0")
LIMIT=262144

def tc(*args):
    from m0_h2228_three_runner_relay import root
    return root("tc",*args).stdout

def read_class(raw):
    # tc in the Windows runner's Ubuntu guest prints classes as text.
    [head]=[line for line in raw.splitlines() if line.split()[:3]==["class","htb","43:1"]]
    from decimal import Decimal
    units={"bit":1,"Kbit":1_000,"Mbit":1_000_000,"Gbit":1_000_000_000}
    values={k:Decimal(n)*units[u] for k,n,u in
            re.findall(r"\b(rate|ceil)\s+(\d+(?:\.\d+)?)([KMG]?bit)\b",head)}
    assert values=={"rate":LINE,"ceil":LINE},head
    blocks=re.split(r"(?m)^class ",raw)
    [block]=[s for s in blocks if s.split()[:2]==["htb","43:1"]]
    result=re.search(r"(?m)^\s*Sent\s+(\d+) bytes\s+(\d+) pkt\s+\(dropped\s+(\d+),\s+overlimits\s+(\d+)(?:\s+requeues\s+(\d+))?\)",block)
    assert result,block
    b,p,d,o,r=result.groups()
    return {"rate_bps":int(values["rate"]),"ceil_bps":int(values["ceil"]),
            "bytes":int(b),"packets":int(p),"drops":int(d),"overlimits":int(o),
            "requeues":None if r is None else int(r),"readback":head}

def snapshot():
    from m0_w3_wsl_l4_path import snapshot as existing
    row=existing()
    row["classes"]={dev:read_class(tc("-s","class","show","dev",dev)) for dev in DEVS}
    row["filters"]={dev:tc("-s","filter","show","dev",dev,"parent","41:") for dev in DEVS}
    assert all("flowid 41:2" in row["filters"][dev] for dev in DEVS)
    return row

def verify_filters(row,host):
    from m0_w3_wsl_l4_path import PEER
    for dev,src,dst,p,m in ((DEVS[0],host,PEER,0x000001bb,0x0000ffff),
                            (DEVS[1],PEER,host,0x01bb0000,0xffff0000)):
        raw=row["filters"][dev]
        expected={(int(ipaddress.IPv4Address(src)),0xffffffff,12),
                  (int(ipaddress.IPv4Address(dst)),0xffffffff,16),
                  (0x00060000,0x00ff0000,8),(p,m,20)}
        found={(int(v,16),int(mask,16),int(pos)) for v,mask,pos in
               re.findall(r"(?mi)^\s*match\s+(?:0x)?([0-9a-f]{8})/(?:0x)?([0-9a-f]{8})\s+at\s+(\d+)\b",raw)}
        assert found==expected and len(re.findall(r"\bflowid\s+41:2\b",raw))==1,(dev,raw)
    return True

def release(go,stamp):
    p=pathlib.Path(go);s=pathlib.Path(stamp)
    tmp=p.with_suffix(".pending")
    with tmp.open("x",encoding="ascii") as f:f.write("IID_APPLIED\n")
    assert not p.exists() and not s.exists()
    tmp.replace(p)
    now=(time.time_ns()+999)//1000
    st=s.with_suffix(".pending-release")
    with st.open("x",encoding="ascii") as f:f.write(str(now))
    st.replace(s)
    return now

def capture(stamp,dev,filter_):
    path=pathlib.Path(stamp)
    assert dev in DEVS
    child=subprocess.Popen(["tcpdump","-i",dev,"-Q","out","-n","-p","-s","64","-tt","-l",filter_],
        stdout=subprocess.PIPE,text=True)
    cut=None
    try:
        for line in child.stdout:
            if cut is None and path.exists():cut=int(path.read_text(encoding="ascii"))
            m=re.match(r"^(\d+)\.(\d{6})\s+IP ",line)
            if m and cut is not None and 1_000_000*int(m[1])+int(m[2])>=cut:
                print(line.rstrip(),flush=True)
                return
        raise RuntimeError("no authenticated IID lane header after business release")
    finally:
        if child.poll() is None:child.terminate()
        child.wait();child.stdout.close()

def cap(host):
    from m0_w3_wsl_l4_path import GW,PEER,OUTER_PORT
    host=str(ipaddress.IPv4Address(host))
    for dev,src,dst,port in ((DEVS[0],host,PEER,"dport"),(DEVS[1],PEER,host,"sport")):
        tc("qdisc","replace","dev",dev,"root","handle","41:","prio","bands","2","priomap",*["0"]*16)
        tc("qdisc","add","dev",dev,"parent","41:2","handle","43:","htb","default","1")
        tc("class","add","dev",dev,"parent","43:","classid","43:1","htb",
            "rate","50mbit","ceil","50mbit","burst","16kb","cburst","16kb")
        tc("qdisc","add","dev",dev,"parent","43:1","handle","42:","netem","limit",str(LIMIT))
        tc("filter","add","dev",dev,"parent","41:","protocol","ip","prio","5","u32",
            "match","ip","src",src+"/32","match","ip","dst",dst+"/32","match","ip","protocol","6","0xff",
            "match","ip",port,OUTER_PORT,"0xffff","flowid","41:2")
    # Fixture-owned local GW -> veth probe, before either authentic product owner.
    # It calibrates Ethernet vs IP accounting for the measured uplink only.
    dev=DEVS[0];port=55991;count,payload=32,1024
    tc("filter","add","dev",dev,"parent","41:","protocol","ip","prio","4","u32",
        "match","ip","src",GW+"/32","match","ip","dst",PEER+"/32","match","ip","protocol","17","0xff",
        "match","ip","dport",str(port),"0xffff","flowid","41:2")
    try:
        before=snapshot()["classes"][dev]
        with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
            s.bind((GW,0))
            for _ in range(count):assert s.sendto(b"G"*payload,(PEER,port))==payload
        time.sleep(.3)
        after=snapshot()["classes"][dev]
    finally:
        tc("filter","del","dev",dev,"parent","41:","protocol","ip","prio","4","u32")
    n=after["packets"]-before["packets"];octets=after["bytes"]-before["bytes"]
    row=snapshot();verify_filters(row,host)
    row["forward_calibration"]={"packets":n,"payload_bytes":payload,"class_bytes":octets,
        "basis":"L2_ETHERNET_WITHOUT_FCS" if (n,octets)==(count,count*(payload+20+8+14)) else "UNPROVEN_L2"}
    return row

def verify_iid(row,loss):
    assert loss in LOSS and set(row["qdiscs"])==set(row["classes"])==set(DEVS)
    for dev in DEVS:
        q=row["qdiscs"][dev];o=q["options"];d=o["delay"]; r=o["loss-random"]
        assert q["handle"]=="42:" and q["parent"]=="43:1" and o["limit"]==LIMIT,q
        assert d["delay"]==.3 and not (d.get("jitter",0) or d.get("correlation",0)),o
        assert math.isclose(r["loss"],loss/100,abs_tol=1e-7) and not r.get("correlation",0),o
        assert not set(o)&{"loss-state","loss-gemodel","duplicate","reorder","corrupt"},o
        c=row["classes"][dev]
        assert c["rate_bps"]==c["ceil_bps"]==LINE and "flowid 41:2" in row["filters"][dev],c

def damage(loss):
    assert loss in LOSS
    for dev in DEVS:
        tc("qdisc","change","dev",dev,"parent","43:1","handle","42:","netem",
           "delay","300ms","loss","random",str(loss)+"%","limit",str(LIMIT))
    row=snapshot();verify_iid(row,loss);return row

def undamage():
    # Preserve the verified HTB line rate across real owned Stop; take the
    # business IID counters first, then return to zero impairment.
    for dev in DEVS:
        tc("qdisc","change","dev",dev,"parent","43:1","handle","42:","netem",
           "delay","0ms","loss","random","0%","limit",str(LIMIT))
    return snapshot()

def gate(path):
    end=time.monotonic()+35
    while not path.exists() or path.read_text(encoding="ascii").strip()!="IID_APPLIED":
        if time.monotonic()>=end:raise TimeoutError("actual Game IID route readback gate")
        time.sleep(.02)

def receive(s,host,*,count_limit,routed_window):
    start,seconds,rate,tail=routed_window
    end=start+seconds;stop=end+tail
    peer=s.getpeername();b=bytearray(SIZE+1);seen=bytearray(count_limit)
    bins=[0]*seconds;gaps=array.array("d");previous=None
    count=late=bad=duplicate=outside=0;maximum=-1
    while time.monotonic()<stop:
        try:n=s.recv_into(b)
        except socket.timeout:continue
        now=time.monotonic()
        if now>=stop:break
        if n!=SIZE or b[8:SIZE]!=PADDING:
            bad+=1;continue
        seq,=struct.unpack_from("!Q",b)
        if seq>=count_limit:
            outside+=1;continue
        if seen[seq]:
            duplicate+=1;continue
        seen[seq]=1;count+=1;maximum=max(maximum,seq)
        if now<end:
            bins[int(now-start)]+=1
            if previous is not None:gaps.append((now-previous)*1000)
            previous=now
        else:late+=1
    holes=[(m.start(),m.end()) for m in re.finditer(b"\x00+",seen)]
    inode=os.readlink("/proc/self/fd/"+str(s.fileno()))[8:-1]
    rows=[x.split() for x in pathlib.Path("/proc/net/udp").read_text().splitlines()[1:]]
    [kernel_drops]=[int(x[-1]) for x in rows if x[9]==inode]
    rank=sorted(gaps)
    return {"kind":"udp-up-receiver","host":host,"peer":peer,"size":SIZE,
        "received":count,"max_seq":maximum,"duplicates":duplicate,"bad":bad,"outside":outside,
        "tail_received":late,"tail_budget_s":tail,"rx_window_local_s":seconds,
        "rx_unique_by_local_s":bins,"rx_within_local_window":sum(bins),"holes":holes,
        "rx_ipg_p99_ms":rank[(99*len(rank)+99)//100-1] if rank else None,
        "socket_drops":kernel_drops}

def application(sender,receiver,mode,token):
    rate=RATE[mode];maximum=rate*SECONDS//(8*SIZE)
    a,b=sender["locator"],receiver["locator"]
    assert a["scope"]==b["scope"]=="PRE_SHAPE_SAME_SOCKET" and a["token"]==b["token"]==token
    assert a["local"]==sender["local"] and a["local"][0]=="10.66.0.2" and a["peer"]==sender["remote"]==b["local"]==["10.66.0.1",5403]
    assert b["peer"]==receiver["peer"] and b["peer"][0] in ("10.66.0.1","10.66.0.2")
    assert sender["seconds"]==receiver["rx_window_local_s"]==SECONDS and sender["size"]==receiver["size"]==SIZE
    n=sender["sent"];r=receiver["received"];late=receiver["tail_received"]
    assert sender["offer_qualified"] and not sender["error"] and .95*maximum<=n<=maximum
    assert 69.0<=sender["elapsed_s"]<=72.0
    assert sender["target_mbps"]==rate/1e6 and .95*rate<=sender["offer_mbps"]*1e6<=1.03*rate
    bins=sender["completed_bursts_packet_counts_by_local_s"]
    assert len(bins)==SECONDS and sum(bins)+sender["completed_bursts_tail_packets"]==n
    steady=sum(bins[WARMUP:])*8*SIZE/STEADY
    assert .95*rate<=steady<=1.03*rate
    assert receiver["tail_budget_s"]==TAIL and 0<r<=n and receiver["max_seq"]<n
    assert not (receiver["duplicates"] or receiver["outside"] or receiver["bad"])
    assert sum(receiver["rx_unique_by_local_s"])+late==r and receiver["rx_within_local_window"]>0
    missing=[min(hi,n)-lo for lo,hi in receiver["holes"] if lo<n]
    assert sum(missing)==n-r
    return {"direction":"WINDOWS_TO_LINUX_UDP","offered_mbps":sender["offer_mbps"],
        "steady_offered_mbps":steady/1e6,"app_payload_bytes":n*SIZE,"sent":n,"received":r,
        "missing":n-r,"max_consecutive_missing":max(missing,default=0),"late":late,
        "linux_socket_drops":receiver["socket_drops"],"linux_local_rx_ipg_p99_ms":receiver["rx_ipg_p99_ms"],
        "sender_completed_bursts_by_local_second":bins,"receiver_arrivals_by_local_second":receiver["rx_unique_by_local_s"]}

def evaluate(before,after,loss,host):
    verify_iid(before,loss);verify_iid(after,loss)
    verify_filters(before,host);verify_filters(after,host)
    d={}
    for dev in DEVS:
        q0,q1=before["qdiscs"][dev],after["qdiscs"][dev]
        c0,c1=before["classes"][dev],after["classes"][dev]
        assert q0["options"]==q1["options"] and q0["handle"]==q1["handle"]
        packets=q1["packets"]-q0["packets"];drops=q1["drops"]-q0["drops"];n=packets+drops
        p=loss/100
        assert packets>0 and drops>0 and abs(drops/n-p)<=max(.006,5*math.sqrt(p*(1-p)/n)),(dev,packets,drops)
        cb=c1["bytes"]-c0["bytes"];cd=c1["drops"]-c0["drops"]
        assert cb>0 and cd>=0
        d[dev]={"netem_packets":packets,"netem_drops":drops,"observed_iid_pct":100*drops/n,
            "class_sent_bytes":cb,"class_sent_packets":c1["packets"]-c0["packets"],
            "class_drops":cd,"other_class_drops":max(0,cd-drops),"rate_bps":c1["rate_bps"]}
    return d

def run_case(cell,root,out,mode,host,peer,lanes,loss,wsl_base,server_cmd,unix,ready,router):
    # Existing native READY and route checks are owned by the caller. Capture
    # post-release headers on the forward egress only. Reverse is control.
    lab=root/"tools/m0_wl_game_iid.py"
    token=os.urandom(12).hex()
    go=(out/("game-iid-"+token+".go")).resolve()
    stamp=go.with_suffix(".release-us")
    lp=out/"linux-game-iid-app.log";wp=out/"windows-game-iid-app.log"
    children=[];receipts={};changed=False
    from contextlib import ExitStack
    with ExitStack() as stack:
        def spawn(cmd,path):
            f=stack.enter_context(path.open("w"))
            p=subprocess.Popen(cmd,stdout=f,stderr=subprocess.STDOUT)
            children.append(p)
            return p
        try:
            lt=spawn(server_cmd("python3","-u",unix(lab),"routed-receiver","10.66.0.1","10.66.0.2",token,unix(go),mode),lp)
            ready(lp,"UDP_ROUTED_RECEIVER_BOUND",lt,15)
            wt=spawn([sys.executable,"-u",str(lab),"routed-sender","10.66.0.2","10.66.0.1",token,str(go),mode],wp)
            ready(lp,"UDP_ROUTED_LOCATOR_READY",lt,15)
            ready(wp,"UDP_ROUTED_LOCATOR_READY",wt,15)
            changed=True
            before=router("damage",str(loss));verify_filters(before,host)
            cell["netem_before"]=before
            for lane,port in lanes.items():
                logfile=out/("iid-forward-lane"+lane+".log")
                flt=f"ip and tcp and src host {host} and dst host {peer} and src port {port} and dst port 443"
                p=spawn([*wsl_base,"timeout","88","python3","-u",unix(lab),"capture",
                        unix(stamp),DEVS[0],flt],logfile)
                ready(logfile,"listening on",p,6)
                receipts[lane]=(p,logfile)
            released=router("release",unix(go),unix(stamp))
            cell["release_linux_epoch_us"]=released
            print(f"GAME_IID_{mode.upper()}_LOAD_RELEASE iid_pct={loss} lanes={len(lanes)}",flush=True)
            end=time.monotonic()+SECONDS+TAIL+15
            for p in (wt,lt):
                if p.wait(timeout=max(.1,end-time.monotonic())):raise RuntimeError("Game IID native UDP app failed")
            after=router("snapshot")
            cell["netem_after"]=after
            cell["egress"]=evaluate(before,after,loss,host)
            headers={}
            for lane,(p,logfile) in receipts.items():
                [line]=[v for v in logfile.read_text().splitlines() if re.match(r"^\d+\.\d{6}\s+IP ",v)]
                sec,sub=line.split()[0].split(".")
                assert p.wait(timeout=2)==0 and released<=int(sec)*1_000_000+int(sub)<=round(after["wall_unix"]*1_000_000)
                headers[lane]=line
            assert set(headers)==set(lanes)
            cell["forward_authenticated_lane_headers"]=headers
            cell["reverse_scope"]="MATCHED_SERVER_443_AND_PEER_REAL_COUNTERS_NO_REVERSE_BULK"
            a=json.loads(wp.read_text().splitlines()[-1]);b=json.loads(lp.read_text().splitlines()[-1])
            cell["app"]=application(a,b,mode,token)
            cell["status"]="APP_AND_REAL_IID_MEASURED_AWAITING_OWNED_STOP"
        finally:
            for p in children:
                if p.poll() is None:
                    p.terminate()
                    try:p.wait(timeout=3)
                    except subprocess.TimeoutExpired:p.kill();p.wait(timeout=2)
            if changed:cell["cap_preserved_for_stop"]=router("undamage")
            go.unlink(missing_ok=True);stamp.unlink(missing_ok=True)
            go.with_suffix(".pending").unlink(missing_ok=True)
            stamp.with_suffix(".pending-release").unlink(missing_ok=True)

def ledgers(report,windows,linux,lanes):
    def one(pattern,text):
        [v]=re.findall(pattern,text,re.MULTILINE)
        return tuple(map(int,v)) if isinstance(v,tuple) else int(v)
    f,r,ppm=one(r"^WBD_GAME_WINDOWS_NORMAL_OUTER_WIRE first_record_wire_bytes=(\d+) copy_record_wire_bytes=(\d+) r_f_ppm=(\d+) exact_npf_copied=1 source_original=1\s*$",windows)
    n=one(r"^WBD_GAME_FEC_NORMAL_OUTER_STOP copied_appearance=(\d+) firstsend_records=\[[^]]+\] normal_ack_gap=1 same_original_pn_seq=1 no_fec_recovery_credit=1\s*$",windows)
    rn,lf,lr=one(r"^WBD_GAME_FEC_LINUX_NORMAL_OUTER_STOP copied_appearance=(\d+) first_record_wire_bytes=(\d+) copy_record_wire_bytes=(\d+) original_pn_seq_only=1 no_fec_credit=1 peer_ack_after_aead=1\s*$",linux)
    assert f>0 and ppm==r*1_000_000//f and bool(n)==bool(r) and bool(rn)==bool(lr)
    assert f>=r and lf>=lr
    tw,td,ti=one(r"^WBD_XDP_TX_STOP published=(\d+) completed_before_close=(\d+) [^\r\n]*\binvalid=(\d+)",windows)
    rw,rt=one(r"^WBD_XDP_RX_STOP received=\d+ [^\r\n]*\bdropped=(\d+) truncated=(\d+)",windows)
    lp,lc,lfull,lpend=one(r"^WBD_M0_ARCH_L4_STOP published=(\d+) completed=(\d+) full=(\d+) kicks=\d+ pending=(\d+)\s*$",linux)
    assert tw>0 and tw==td and lp==lc and lpend==0
    assert report["outer_repair"]["windows"] and report["outer_repair"]["linux"] and report["outer_repair"]["enabled"]==1
    t=report["owner_clock"]
    assert t["launch"]<=t["ready"]<t["stop"]<=t["join"]
    lo=t["stop"]-t["ready"];hi=t["join"]-t["launch"]
    assert lo>=SECONDS*.99
    same=report["cap_ready"]["forward_calibration"]["basis"]=="L2_ETHERNET_WITHOUT_FCS"
    clo,chi=LINE/8*lo,LINE/8*hi
    return {"windows_uplink":{"basis":"V3_L2_NO_FCS_FIRST_DATA_INCLUDING_FEC_AND_SCHEDULED_LANE_FIRST_COPIES",
            "F":f,"R_definite_same_pn_seq":r,"R_packets":n,"R_over_F":r/f,
            "R_uncertain":"NOT_EXPORTED_BY_THIS_GAME_PIN","F_per_app_byte":f/report["app"]["app_payload_bytes"],
            "F_C_ratio_interval":[f/chi,f/clo] if same else None,
            "R_C_ratio_interval":[r/chi,r/clo] if same else None,
            "F_plus_R_over_C_interval":[(f+r)/chi,(f+r)/clo] if same else None,
            "C_bytes_interval":[clo,chi] if same else None,"owner_window_s":[lo,hi]},
        "linux_reverse_only":{"basis":"L3_IPV4_TCP_NO_ETHERNET","F":lf,"R_definite_same_pn_seq":lr,"R_packets":rn,
            "R_over_F":lr/lf if lf else None,"C_ratio":None,"scope":"NO_INDEPENDENT_REVERSE_BULK"},
        "lanes":lanes,"line_rate_bps_per_direction":LINE,"c_layer_calibration":report["cap_ready"]["forward_calibration"],
        "capacity_basis_qualified":same,
        "observed_host_counts":{"windows_xdp_tx_completed":td,"windows_xdp_tx_invalid":ti,
            "windows_xdp_rx_dropped":rw,"windows_xdp_rx_truncated":rt,
            "linux_reverse_xsk_completed":lc,"linux_reverse_xsk_full":lfull},
        "no_additional_forward_class_or_socket_drops_observed":
            report["egress"]["l4router0"]["other_class_drops"]==0 and report["app"]["linux_socket_drops"]==0}

if __name__=="__main__":
    op,*args=sys.argv[1:]
    if op in ("routed-sender","routed-receiver"):
        local,remote,token,path,mode=args
        row=routed_upload(op.rsplit("-",1)[-1],local,remote,token,lambda:gate(pathlib.Path(path)),
            seconds=SECONDS,rate_bps=RATE[mode],tail_s=TAIL,recv_fn=receive)
    elif op=="cap":row=cap(args[0])
    elif op=="damage":row=damage(int(args[0]))
    elif op=="snapshot":row=snapshot()
    elif op=="undamage":row=undamage()
    elif op=="release":row=release(*args)
    elif op=="capture":
        capture(*args);sys.exit(0)
    else:raise ValueError(op)
    print(json.dumps(row),flush=True)
