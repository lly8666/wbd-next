"""Scoped Windows/WSL Normal-off IID outer-repair fixture; never product code."""
import json, math, pathlib, re, socket, struct, sys, time

LINE=50_000_000
OFFER=33_700_000
FIXED6_OFFER=14_500_000
WARMUP=10
STEADY=60
SECONDS=WARMUP+STEADY
TAIL=12
DELAY_MS=300
V3_START=.8/1.1
MTU=1460
PCT=(1,5,10,30)
DATA_DEV="l4router0"
DEVICES=(DATA_DEV,"eth0")
LIMIT=262144
SIZES=(64,1287)
PAD=b"V"*(SIZES[1]-8)

def size(seq):
    return SIZES[int(bool(seq%100))]

def gate(path):
    stop=time.monotonic()+35
    while not path.exists() or path.read_text(encoding="ascii").strip()!="IID_APPLIED":
        if time.monotonic()>=stop:raise TimeoutError("verified IID load gate")
        time.sleep(.02)

def send(s,host,*,seconds,rate_bps,second_bins):
    assert seconds==SECONDS and rate_bps in (OFFER,FIXED6_OFFER) and second_bins
    wall=time.time()
    start=time.monotonic()
    windows=[0]*seconds
    data=bytearray(b"\0"*8+PAD)
    n=octets=0
    due=start
    while time.monotonic()<start+seconds:
        remaining=due-time.monotonic()
        if remaining>0:time.sleep(remaining)
        tick=time.monotonic()-start
        if tick>=seconds:break
        # Pace actual mixed payload bytes, not packet count. Bound catch-up to
        # one short burst; never overflow the calibrated line with large debt.
        due=max(due,time.monotonic()-.01)
        slot=min(seconds-1,int(tick))
        for _ in range(16):
            length=size(n)
            if octets+length>rate_bps*seconds//8:break
            struct.pack_into("!Q",data,0,n)
            if s.send(memoryview(data)[:length])!=length:raise RuntimeError("short UDP send")
            n+=1;octets+=length;windows[slot]+=length;due+=length*8/rate_bps
        if octets+size(n)>rate_bps*seconds//8:
            time.sleep(max(0,start+seconds-time.monotonic()))
            break
    return {"sent":n,"sent_payload_bytes":octets,"offer_mbps":octets*8/seconds/1e6,
        "seconds":seconds,"elapsed_s":time.monotonic()-start,"window_start_unix":wall,
        "warmup_s":WARMUP,"steady_s":STEADY,"payload_bytes_by_second":windows,"target_bps":rate_bps,
        "socket_sndbuf":s.getsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF)}

def receive(s,host,*,count_limit,routed_window):
    gate_start,seconds,rate_bps,tail_s=routed_window
    assert seconds==SECONDS and rate_bps in (OFFER,FIXED6_OFFER) and tail_s==TAIL
    deadline=gate_start+seconds+tail_s
    seen=bytearray(count_limit+1000)
    n=octets=duplicates=bad=0
    max_seq=-1
    while time.monotonic()<deadline:
        try:data=s.recv(SIZES[1]+1)
        except socket.timeout:continue
        seq=int.from_bytes(data[:8],"big")
        if seq>=len(seen) or len(data)!=size(seq) or data[8:]!=PAD[:len(data)-8]:
            bad+=1
        elif seen[seq]:
            duplicates+=1
        else:
            seen[seq]=1;n+=1;octets+=len(data);max_seq=max(seq,max_seq)
    inode=pathlib.Path("/proc/self/fd/"+str(s.fileno())).readlink().as_posix()[8:-1]
    [drops]=[int(f[-1]) for f in (x.split() for x in pathlib.Path("/proc/net/udp").read_text().splitlines()[1:]) if f[9]==inode]
    return {"received":n,"received_payload_bytes":octets,"max_seq":max_seq,
        "bad":bad,"duplicates":duplicates,"socket_drops":drops,"tail_s":tail_s}

def run_tc(*args):
    from m0_h2228_three_runner_relay import root
    return root("tc",*args).stdout

def read_htb(text,handle,expected_bps=LINE):
    # Noble's tc class printer is text even with -j. Reuse the text
    # counter parser already qualified by the native Linux wire shaper.
    from decimal import Decimal
    from m0_dual_tcp_symmetric_matrix import tc_text_stats
    kind="class htb"
    [head]=[line for line in text.splitlines() if line.split()[:3]==["class","htb",handle]]
    rates=re.findall(r"\b(rate|ceil)\s+(\d+(?:\.\d+)?)([KMGT]?bit)\b",head)
    assert len(rates)==2 and set(k for k,_,_ in rates)=={"rate","ceil"},head
    scale={"bit":1,"Kbit":1000,"Mbit":1000**2,"Gbit":1000**3,"Tbit":1000**4}
    bps={k:Decimal(n)*scale[u] for k,n,u in rates}
    assert all(x==expected_bps for x in bps.values()),(head,bps)
    return {"class":"htb","handle":handle,"options":{k:int(v/8) for k,v in bps.items()},
        **tc_text_stats(text,kind,handle),"readback":text}

def capacity_snapshot():
    from m0_w3_wsl_l4_path import snapshot
    row=snapshot()
    row["classes"]={};row["filters"]={}
    for dev in DEVICES:
        row["classes"][dev]=read_htb(run_tc("-s","class","show","dev",dev),"43:1")
        text=run_tc("-s","filter","show","dev",dev,"parent","41:")
        assert "flowid 41:2" in text,(dev,text)
        row["filters"][dev]=text
    return row

def capacity(host):
    from m0_w3_wsl_l4_path import GW,PEER,OUTER_PORT
    for dev,src,dst,port in ((DATA_DEV,host,PEER,"dport"),("eth0",PEER,host,"sport")):
        run_tc("qdisc","replace","dev",dev,"root","handle","41:","prio","bands","2","priomap",*["0"]*16)
        run_tc("qdisc","add","dev",dev,"parent","41:2","handle","43:","htb","default","1")
        run_tc("class","add","dev",dev,"parent","43:","classid","43:1","htb",
            "rate","50mbit","ceil","50mbit","burst","16kb","cburst","16kb")
        run_tc("qdisc","add","dev",dev,"parent","43:1","handle","42:","netem","limit",str(LIMIT))
        run_tc("filter","add","dev",dev,"parent","41:","protocol","ip","prio","5","u32",
            "match","ip","src",src+"/32","match","ip","dst",dst+"/32","match","ip","protocol","6","0xff",
            "match","ip",port,OUTER_PORT,"0xffff","flowid","41:2")
    # Probe the exact forward class with known UDP frames BEFORE any owner.
    # This is local GW→netns-veth data, not part of either ledger or workload.
    dev=DATA_DEV
    port="55991"
    run_tc("filter","add","dev",dev,"parent","41:","protocol","ip","prio","4","u32",
        "match","ip","src",GW+"/32","match","ip","dst",PEER+"/32","match","ip","protocol","17","0xff",
        "match","ip","dport",port,"0xffff","flowid","41:2")
    try:
        before=capacity_snapshot()["classes"][dev]
        with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as p:
            p.bind((GW,0))
            count,payload=32,1024
            for _ in range(count):
                assert p.sendto(b"Q"*payload,(PEER,int(port)))==payload
        time.sleep(.3)
        after=capacity_snapshot()["classes"][dev]
        packets=after["packets"]-before["packets"]
        measured=after["bytes"]-before["bytes"]
    finally:
        run_tc("filter","del","dev",dev,"parent","41:","protocol","ip","prio","4","u32")
    row=capacity_snapshot()
    basis="L2_ETHERNET_WITHOUT_FCS" if (packets,measured)==(count,count*(payload+20+8+14)) else "UNPROVEN_L2"
    row["forward_calibration"]={"device":dev,"packets":packets,"udp_payload":payload,
        "class_byte_delta":measured,"bytes_per_frame":measured/packets if packets else None,"basis":basis}
    return row

def damage(loss):
    assert loss in PCT
    for dev in DEVICES:
        run_tc("qdisc","change","dev",dev,"parent","43:1","handle","42:","netem",
            "delay",str(DELAY_MS)+"ms","loss","random",str(loss)+"%","limit",str(LIMIT))
    row=capacity_snapshot()
    verify_damage(row,loss)
    return row

def verify_damage(snapshot,loss):
    assert set(snapshot["qdiscs"])==set(DEVICES),snapshot
    for dev,q in snapshot["qdiscs"].items():
        opts=q["options"]
        d,iid=opts["delay"],opts["loss-random"]
        assert q["parent"]=="43:1" and opts["limit"]==LIMIT and d["delay"]==DELAY_MS/1000 and not d.get("jitter"),opts
        assert math.isclose(iid["loss"],loss/100,abs_tol=1e-7) and not iid.get("correlation",0),opts
        assert all(k not in opts for k in ("loss-state","loss-gemodel","duplicate","reorder","corrupt")),opts
        cls=snapshot["classes"][dev]
        assert cls["options"]["rate"]==cls["options"]["ceil"]==LINE//8 and "flowid 41:2" in snapshot["filters"][dev],(dev,cls)

def payload_count(n):
    small=(n+99)//100
    return small*SIZES[0]+(n-small)*SIZES[1]

def verify_application(t,r,loc):
    a,b=t["locator"],r["locator"]
    assert a["scope"]==b["scope"]=="PRE_SHAPE_SAME_SOCKET" and a["token"]==b["token"]==loc["token"]
    assert a["local"]==b["peer"]==loc["client"] and a["peer"]==b["local"]==loc["origin"],(a,b,loc)
    assert r["received"]>0 and 0<=r["max_seq"]<t["sent"] and r["received"]<=t["sent"]
    assert r["bad"]==r["duplicates"]==0 and r["tail_s"]==TAIL
    assert t["seconds"]==SECONDS and len(t["payload_bytes_by_second"])==SECONDS
    assert payload_count(t["sent"])==sum(t["payload_bytes_by_second"])==t["sent_payload_bytes"]
    assert t["elapsed_s"]>=SECONDS*.99 and r["received_payload_bytes"]<=t["sent_payload_bytes"]
    return {"scope":"SINGLE_WINDOWS_UPLINK_UDP","offered_bytes":t["sent_payload_bytes"],
        "offered_mbps":t["offer_mbps"],"steady_offered_mbps":sum(t["payload_bytes_by_second"][WARMUP:])*8/STEADY/1e6,
        "sent_packets":t["sent"],"received_packets":r["received"],"received_bytes":r["received_payload_bytes"],
        "missing_packets":t["sent"]-r["received"],"socket_drops":r["socket_drops"],"application_sequence_accounted":True}

def endpoint_health(win,linux):
    def matched(label,s):
        [row]=[x for x in s.splitlines() if x.startswith(label+" ")]
        return {k:v for k,v in re.findall(r"(\w+)=([0-9x]+)",row)}
    wt=matched("WBD_XDP_TX_STOP",win)
    wr=matched("WBD_XDP_RX_STOP",win)
    lc=matched("WBD_M0_ARCH_L4_STOP",linux)
    return (int(wt["published"])>0 and wt["published"]==wt["completed_before_close"]
        and wt["invalid"]=="0" and wt["stats_hr"]=="0x00000000"
        and wr["dropped"]==wr["truncated"]=="0" and wr["stats_hr"]=="0x00000000"
        and int(lc["published"])>0 and lc["published"]==lc["completed"] and lc["full"]==lc["pending"]=="0")

def repair_report(row,text,proven_no_host_drop):
    def fields(k):
        [line]=[x.split(k,1)[1] for x in text.splitlines() if k in x]
        return line,{k:int(v) for k,v in re.findall(r"(\w+)=(\d+)",line)}
    assert fields("WBD_WINDOWS_OUTER_REPAIR_EFFECTIVE ")[1]["enabled"]==1
    raw,m=fields("WBD_WINDOWS_NATIVE_OUTER_REPAIR ")
    _,cursor=fields("WBD_WINDOWS_NATIVE_OUTER_CURSOR ")
    f,ra,ru,k,n=[m[a] for a in ("source_wire_bytes","repair_accepted_wire_bytes","repair_uncertain_wire_bytes","control_wire_bytes","repair_packets")]
    charged=ra+ru
    assert "joined=true" in raw and f>0 and 0<=ra<=n*(MTU+14) and bool(ra)==bool(n)
    assert m["r_to_f_ppm"]==charged*1_000_000//f and m["r_to_total_ppm"]==charged*1_000_000//(f+charged+k)
    loss=row["loss_pct"];c0,c1=row["netem_before"],row["netem_after"]
    verify_damage(c0,loss);verify_damage(c1,loss)
    before=row["iid_capacity_ready"]
    same_layer=before["forward_calibration"]["basis"]=="L2_ETHERNET_WITHOUT_FCS"
    data={}
    for dev,d in row["netem_delta"].items():
        n0=d["packets"]+d["drops"]
        observed=d["drops"]/n0
        allowance=max(.006,5*math.sqrt((loss/100)*(1-loss/100)/n0))
        assert d["drops"]>0 and d["packets"]>0 and abs(observed-loss/100)<=allowance,(dev,observed,allowance)
        diff=c1["classes"][dev]["drops"]-c0["classes"][dev]["drops"]
        data[dev]={"qdisc_packets":d["packets"],"qdisc_drops":d["drops"],"observed_loss_pct":100*observed,
            "observed_allowance_pct":100*allowance,"htb_other_drops":max(0,diff-d["drops"]),
            "classified_bytes":c1["classes"][dev]["bytes"]-c0["classes"][dev]["bytes"]}
        assert data[dev]["classified_bytes"]>0 and c0["classes"][dev]["options"]==c1["classes"][dev]["options"],dev
    # The single original native ledger is cumulative, not a mid-run sample.
    # These same Windows monotonic edges tightly enclose its real lifetime;
    # no borrowing a nominal app-window C or claiming unsupported precision.
    t=row["iid_times"]
    assert t["launch"]<=t["ready"]<t["stop_signal"]<=t["joined"]
    lo,hi=t["stop_signal"]-t["ready"],t["joined"]-t["launch"]
    assert lo>=SECONDS*.99
    capacity_lo,capacity_hi=LINE/8*lo,LINE/8*hi
    load=row["iid_udp"]
    fixed6=row["mode"]=="fixed"
    offer=(FIXED6_OFFER if fixed6 else OFFER)/1e6
    assert row["rate_mbps"]==offer
    offer_qualified=load["offered_mbps"]>=.95*offer and load["steady_offered_mbps"]>=.95*offer
    healthy=(not fixed6 and same_layer and f/capacity_hi>=.95*V3_START and offer_qualified and
        proven_no_host_drop and ru==0 and load["socket_drops"]==0 and cursor["checked_once"]>0
        and all(d["htb_other_drops"]==0 for d in data.values()))
    cap="PASS" if 10*charged<=f else "FAIL"
    if fixed6:verdict="NOT_APPLICABLE_TO_FEC6_HISTORICAL_FEC_OFF_GATE"
    elif loss!=30:verdict="NOT_APPLICABLE_AT_THIS_LOSS"
    elif not same_layer:verdict="NOT_MEASURED_C_LEDGER_LAYER_MISMATCH"
    elif not healthy:verdict="CAPACITY_OR_FEEDBACK_NOT_QUALIFIED"
    elif ra/capacity_hi>=.06:verdict="PASS"
    elif ra/capacity_lo<.06:verdict="FAIL"
    else:verdict="INCONCLUSIVE_OWNER_WINDOW_INTERVAL_STRADDLES_THRESHOLD"
    return {"status":"MEASURED_SCOPE","direction":"windows_to_linux_udp","line_layer":"L2_ETHERNET_WITHOUT_FCS",
        "line_capacity_bps":LINE,"one_way_ms":DELAY_MS,"loss_pct":loss,"window":"FULL_JOINED_WINDOWS_OWNER_BOUNDED_BY_REAL_MONOTONIC_EDGES",
        "owner_window_s":[lo,hi],"C_gate_layer":before["forward_calibration"]["basis"],
        "C_bytes_interval":[capacity_lo,capacity_hi] if same_layer else None,"F":f,"R_retransmitted_accepted":ra,
        "R_uncertain_charged":ru,"K_control":k,"R_packets":n,"R_actual_over_F":ra/f,"R_charged_over_F":charged/f,
        "R_actual_over_C_interval":[ra/capacity_hi,ra/capacity_lo] if same_layer else None,
        "R_charged_over_C_interval":[charged/capacity_hi,charged/capacity_lo] if same_layer else None,
        "F_over_C_interval":[f/capacity_hi,f/capacity_lo] if same_layer else None,"R_actual_over_F_R_K":ra/(f+charged+k),
        "fec_mode":"fixed6" if fixed6 else "off","actual_fec_copy":row["iid_fec6_actual"] if fixed6 else None,
        "offer_target_mbps":offer,"offer_qualified":offer_qualified,"qualified_sustained_load":healthy,
        "observed_endpoint_driver_gate":proven_no_host_drop,"scoped_ack_gap_examined":cursor["checked_once"],
        "cap_10pct":cap,"floor_30pct_R_over_C":verdict,
        "linux_tx":"REVERSE_CONTROL_ONLY_NO_INDEPENDENT_LINUX_DATA_RETRANSMIT_GRADE","egress":data}

if __name__=="__main__":
    action,*args=sys.argv[1:]
    if action in ("sender","receiver"):
        from m0_udp_up_capacity import routed_upload
        local,remote,token,path,*profile=args
        assert profile in ([],["fixed6"]),profile
        r=routed_upload(action,local,remote,token,lambda:gate(pathlib.Path(path)),
            seconds=SECONDS,rate_bps=FIXED6_OFFER if profile else OFFER,tail_s=TAIL,send_fn=send,recv_fn=receive)
    elif action=="cap":r=capacity(args[0])
    elif action=="damage":r=damage(int(args[0]))
    elif action=="snapshot":r=capacity_snapshot()
    else:raise ValueError(action)
    print(json.dumps(r),flush=True)
