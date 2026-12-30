#!/usr/bin/env python3
"""H3299 exact native delayed-Middle-retrans same-host qualification; both directions."""
from h3354_outerquality_check import quality_snapshot,direction_qdisc
import concurrent.futures as cf, base64, hashlib, json, os, pathlib, re, secrets, select, socket, struct, zlib, subprocess as sp, sys, tempfile, threading, time, traceback, statistics as stat
GRADE=int(os.environ.get('H3317_FEC_GRADE','6'))
assert GRADE in (3,4,5,6)
DEFAULT_GATES={"WBD_H3341_SHORT_REPAIR","WBD_H3342_GAME_SHORT_REPAIR","WBD_H3348_GAME_READY_RR","WBD_H3348_GAME_LOW_WATER","WBD_H3349_GAME_WIDE_CACHE","WBD_H3349_GAME_WIDE_PRESSURE"}
def rotation_quality(text,loss_direction):
    """Actual stdout order: distinct accepted sessions follow exact native route promotions."""
    marker="WBD_CLIENT_OUTER_QUALITY_V1 "
    rows=[];invalid=[];promotions=[];deferred=[];new=[];ignored=[];current=None;per={}
    for i,line in enumerate(text.splitlines()):
        if "V4_PUBLIC_NORMAL_TUN_CANDIDATE_DEFERRED role=client" in line:
            deferred.append(dict(line=i,text=line))
        if "V4_PUBLIC_NORMAL_TUN_PROMOTED_AFTER_AUTH_RX " in line:
            promotions.append(dict(line=i,text=line))
        if marker not in line:continue
        try:
            q=json.JSONDecoder().raw_decode(line.split(marker,1)[1].lstrip())[0]
            sid=q["session"];stamp=q["mono_ms"];ws=q["windows"]
            assert isinstance(sid,int) and sid>0 and isinstance(stamp,int) and stamp>=0
            assert [z["minutes"] for z in ws]==[5,30,60]
            assert all(isinstance(z["coverage_ms"],int) and 0<=z["coverage_ms"]<=z["minutes"]*60000 and z["partial"] is True for z in ws)
        except (ValueError,TypeError,KeyError,AssertionError) as e:
            invalid.append(dict(line=i,text=line,error=str(e)));continue
        row=dict(line=i,report=q);rows.append(row)
        old=per.setdefault(sid,[])
        if old and stamp<old[-1]["report"]["mono_ms"]:
            invalid.append(dict(line=i,text=line,error="per-session clock regression"))
        old.append(row)
        if current is None or sid>current:
            new.append(dict(line=i,session=sid,promotions_seen=len(promotions),deferred_seen=len(deferred),first=q))
            current=sid
        elif sid<current:
            # GUI is required to reject these old-generation events. Preserve
            # them separately; no claim that old RX/drain has already stopped.
            ignored.append(row)
    reset=[];ordered=[]
    for n,x in enumerate(new):
        coverage=x["first"]["windows"][0]["coverage_ms"]
        prior=per[new[n-1]["session"]] if n else []
        old_before=[z["report"]["windows"][0]["coverage_ms"] for z in prior if z["line"]<x["line"]]
        previous=max(old_before,default=None)
        reset.append(dict(session=x["session"],coverage_ms=coverage,prior_coverage_ms=previous,valid=coverage<=15000 and (n==0 or previous is not None and coverage<previous)))
        if n:
            ordered.append(x["promotions_seen"]==n and promotions[n-1]["line"]<x["line"] if len(promotions)>=n else False)
    # Distinct sessions only from actual observations. A final promotion
    # without any sample is not a qualified, observable promotion.
    checks=dict(valid_json=bool(rows) and not invalid,at_least_two_promotions=len(promotions)>=2,
        one_session_per_promotion=len(new)==len(promotions)+1 and bool(new) and new[0]["promotions_seen"]==0,
        candidate_not_visible_before_promotion=bool(ordered) and all(ordered),
        first_window_resets=bool(reset) and all(z["valid"] for z in reset),
        real_candidate_defer=len(deferred)>=len(promotions),
        active_session_clock_non_decreasing=all(a["first"]["mono_ms"]<=b["first"]["mono_ms"] for a,b in zip(new,new[1:])))
    direction={}
    for sid,rr in per.items():
        w=rr[-1]["report"]["windows"][0]
        direction[str(sid)]={"event_count":len(rr),"first":rr[0]["report"],"last":rr[-1]["report"]}
    return dict(rows=rows,invalid=invalid,promotions=promotions,deferred=deferred,session_starts=new,old_after_promotion=ignored,
        resets=reset,per_session=direction,checks=checks,qualifies=all(checks.values()),loss_direction=loss_direction,
        note="Each independently authenticated Normal incarnation has a separate cumulative TX/RX baseline; no sum across generations. GUI accepts increasing session IDs and ignores late old ones; actual raw logs retained.")

def base_repair_rows(k):
    # Exact fec2_owner Profile::redundancy(): High3/4 Strong1 Maximum5/4.
    return min(20,(({3:2,4:3,5:4,6:5}[GRADE]*k+3)//4))
def short_shape(mode):
    cutoff,mult=(12,5) if mode=="fixed" else ((8,4) if mode=="game2-fec" else (4,3))
    return cutoff,mult,base_repair_rows(cutoff+1)
RAW_FLAG='WBD_M0_QOS_FIXTURE_RAW'
P=pathlib.Path
SELF=P(__file__).resolve()
HOST="10.90.0.2"
PORT=18480
UDP=18491
PRESSURE=os.environ.get('H3288_PRESSURE','1')=='1'
FLOWS=int(os.environ.get('H3288_FLOWS','4')) if PRESSURE else 0
SCHED=os.environ.get('H3288_SCHEDULER','small-strict')
PRE_S=5
LOAD_S=int(os.environ.get('H3288_LOAD_S','120'))
POST_S=5
TOTAL_S=PRE_S+LOAD_S+POST_S
TCP_TIMEOUT_S=150
DRAIN_TIMEOUT_S=180
READY_S=20
COLD_S=10
RETIRE_S=125
UDP_SIZE=192
PPS=1302
DIRECTION=os.environ.get('H3288_DIRECTION','up')
assert DIRECTION in ("up","down"),DIRECTION
UP_FLOWS=FLOWS if DIRECTION=="up" else 0
GE=int(os.environ.get('H3299_GE','20'))
GE_DIR=os.environ['H3354_GE_DIRECTION']
assert GE==20 and GE_DIR in ('up','down')
RETRANS_FLAG='WBD_H3299_DELAYED_MIDDLE_RETRANS'
RATE_MODE=os.environ.get("H3338_RATE_MODE","unlimited")
assert RATE_MODE in ("fixed","unlimited")
TARGET_MBPS=int(os.environ.get("H3338_TARGET_MBPS","0"))
assert (RATE_MODE=="fixed" and TARGET_MBPS in (10,20)) or (RATE_MODE=="unlimited" and TARGET_MBPS==0)
TCP_FIXED_UP_BPS=TCP_FIXED_DOWN_BPS=TARGET_MBPS*1_000_000//2
TCP_PACE_NS=4_000_000
A_FLAG=os.environ.get('H3288_FLAG_A','WBD_H3288_READY_QOS')
B_FLAG=os.environ.get('H3288_FLAG_B','WBD_H3288_INGRESS_QOS')
C_FLAG="WBD_H3288_BULK_PRESSURE"
D_FLAG="WBD_H3288_SPARSE_ISOLATION"
RX_FLAG="WBD_H3289_GAME_RX_BATCH"
PACKET_STATS="WBD_M0_RX_PACKET_STATS"
HZ=os.sysconf("SC_CLK_TCK")
def now():return time.monotonic_ns()
def save(p,x):p.write_text(json.dumps(x,indent=2)+"\n")
def sleep_until(t):
    while now()<t:time.sleep(min(.02,max(0,(t-now())/1e9)))
def tcp_io(s,send,gate,seconds,token,target_bps=0):
    block=hashlib.shake_256(token.encode()).digest(65536)
    sha=hashlib.sha256();total=0;errors=[];end="none";bins=[0]*(seconds+1)
    s.settimeout(TCP_TIMEOUT_S);sleep_until(gate)
    last=gate;max_gap=0;pace_sent_ticks=0;pace_missed_ticks=0;max_sendall_ns=0;target_bytes=0
    try:
        if send:
            deadline=gate+seconds*1_000_000_000
            if target_bps:
                # One quantum per absolute 4ms tick, no accumulated token debt or catch-up burst.
                # A late application or blocked socket may miss an offered tick; retain that
                # separately rather than presenting an unformed workload as equal load.
                assert target_bps*TCP_PACE_NS%8_000_000_000==0
                quantum=target_bps*TCP_PACE_NS//8_000_000_000
                ticks=seconds*1_000_000_000//TCP_PACE_NS
                target_bytes=quantum*ticks
                assert 0<quantum<=len(block)
                packet=block[:quantum]
                i=0
                while i<ticks:
                    sleep_until(gate+i*TCP_PACE_NS)
                    stamp=now()
                    if stamp>=deadline:
                        pace_missed_ticks+=ticks-i;break
                    elapsed_tick=min(ticks-1,(stamp-gate)//TCP_PACE_NS)
                    if elapsed_tick>i:
                        pace_missed_ticks+=elapsed_tick-i;i=elapsed_tick
                    s.sendall(packet);finished=now();max_sendall_ns=max(max_sendall_ns,finished-stamp)
                    sha.update(packet);total+=len(packet);pace_sent_ticks+=1
                    k=min(seconds,max(0,int((finished-gate)/1e9)));bins[k]+=len(packet)
                    i+=1
                assert pace_sent_ticks+pace_missed_ticks==ticks
            else:
                while now()<deadline:
                    s.sendall(block);sha.update(block);total+=len(block)
                    k=min(seconds,max(0,int((now()-gate)/1e9)));bins[k]+=len(block)
            s.shutdown(socket.SHUT_WR);end="sent_fin"
            if s.recv(1)==b"":end="eof"
            else:errors.append("unexpected_reply")
        else:
            while True:
                b=s.recv(65536)
                if not b:end="eof";break
                stamp=now();max_gap=max(max_gap,stamp-last);last=stamp
                sha.update(b);total+=len(b);k=min(seconds,max(0,int((stamp-gate)/1e9)));bins[k]+=len(b)
            s.shutdown(socket.SHUT_WR)
    except OSError as e:errors.append(repr(e))
    return dict(bytes=total,sha256=sha.hexdigest(),bins=bins,end=end,errors=errors,send=send,max_gap_ms=max_gap/1e6,target_bps=target_bps if send else 0,target_bytes=target_bytes,pace_sent_ticks=pace_sent_ticks,pace_missed_ticks=pace_missed_ticks,max_sendall_ms=max_sendall_ns/1e6)
def percentiles(samples):
    if not samples:return {}
    a=sorted(samples)
    return {k:round(a[min(len(a)-1,int((len(a)-1)*v))]/1e6,3) for k,v in (("p50_ms",.50),("p95_ms",.95),("p99_ms",.99),("max_ms",1.0))}

HDR=struct.Struct("!8sBIQ")
def clock_receipt():
    return {"time_ns":os.readlink("/proc/self/ns/time"),"timens_offsets":P("/proc/self/timens_offsets").read_text()}
def bit_add(bits,i):
    j,k=divmod(i,8);b=1<<k
    if bits[j]&b:return False
    bits[j]|=b;return True
def pack_bits(bits):return base64.b64encode(zlib.compress(bytes(bits),3)).decode()
def unpack_bits(s):return zlib.decompress(base64.b64decode(s))
def socket_drops(s):
    inode=str(os.fstat(s.fileno()).st_ino)
    rows=[r.split() for r in P("/proc/net/udp").read_text().splitlines()[1:]]
    match=[r for r in rows if r[9]==inode]
    assert len(match)==1,(inode,len(match))
    return int(match[0][-1])

def udp_flow(role,local,remote,port,nonce,kind,direction,gatefile,pps,size,burst):
    voice=kind in ("voice","direct")
    tx=(role=="client")== (direction=="up")
    seconds=TOTAL_S if voice else LOAD_S
    n=seconds*pps
    sent=bytearray((n+7)//8);seen=bytearray(len(sent));echoed=bytearray(len(sent))
    by_tx=[0]*(seconds+1);by_rx=[0]*(seconds+5)
    sent_times={};arrivals={};echo_times={};lat=[[] for _ in range(seconds+5)]
    attempted=blocked=duplicate=invalid=rx_error=echo_send_error=0
    data_tail=bytes(size-HDR.size)
    gatepath=P(gatefile);nonce=bytes.fromhex(nonce)
    def pkt(t,i,stamp):return HDR.pack(nonce,t,i,stamp)+data_tail
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,1024*1024)
        s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
        s.bind((local,port));s.connect((remote,port));s.setblocking(False)
        print("UDP_BOUND",flush=True)
        # Both endpoints create their real peer mapping before the measured gate.
        # Distinct hello type is never counted as measured business.
        for _ in range(3):
            try:s.send(pkt(0,0,now()))
            except OSError:pass
            time.sleep(.05)
        print("UDP_READY",flush=True)
        end=time.monotonic()+30
        while not gatepath.exists():
            assert time.monotonic()<end,"UDP gate unavailable"
            time.sleep(.02)
        all_gate=int(gatepath.read_text()); gate=all_gate if voice else all_gate+PRE_S*1_000_000_000
        stop=gate+(seconds+4)*1_000_000_000
        def recv_thread():
            nonlocal duplicate,invalid,rx_error,echo_send_error
            while now()<stop:
                try:
                    if not select.select([s],[],[],.04)[0]:continue
                    b=s.recv(2048);stamp=now()
                except BlockingIOError:continue
                except OSError:
                    if now()>=gate:rx_error+=1
                    continue
                if len(b)!=size or b[HDR.size:]!=data_tail:invalid+=1;continue
                k,t,i,sent_ns=HDR.unpack_from(b)
                if k!=nonce:invalid+=1;continue
                if t==0:continue
                if i>=n or sent_ns<gate-1_000_000 or sent_ns>stamp:invalid+=1;continue
                if (t==1 and not tx):
                    if not bit_add(seen,i):duplicate+=1;continue
                    j=min(seconds+4,max(0,(stamp-gate)//1_000_000_000));by_rx[j]+=1
                    if voice:arrivals[i]=[sent_ns,stamp]
                    elif i%64==0:lat[j].append(stamp-sent_ns)
                    if voice:
                        try:s.send(pkt(2,i,sent_ns))
                        except OSError:echo_send_error+=1
                elif t==2 and tx and voice:
                    if not bit_add(echoed,i):duplicate+=1;continue
                    echo_times[i]=[sent_ns,stamp]
                else:invalid+=1
        worker=threading.Thread(target=recv_thread);worker.start()
        if tx:
            sleep_until(gate)
            i=0;end_ns=gate+seconds*1_000_000_000
            while i<n and now()<end_ns:
                due=gate+i*1_000_000_000//pps
                sleep_until(due)
                t=now()
                if t>=end_ns:break
                # Skip entire missed burst slots, never pile up a catch-up queue.
                i=max(i,min(n,((t-gate)*pps//1_000_000_000)//burst*burst))
                limit=min(i+burst,n)
                while i<limit and now()<end_ns:
                    stamp=now();attempted+=1
                    try:
                        assert s.send(pkt(1,i,stamp))==size
                    except OSError:blocked+=1
                    else:
                        assert bit_add(sent,i)
                        by_tx[min(seconds,max(0,(stamp-gate)//1_000_000_000))]+=1
                        if voice:sent_times[i]=stamp
                    i+=1
        worker.join()
        drops=socket_drops(s);rcvbuf=s.getsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF)
    print("UDP_RESULT "+json.dumps(dict(role=role,tx=tx,kind=kind,direction=direction,clock=clock_receipt(),gate_ns=gate,
        size=size,pps=pps,seconds=seconds,planned=n,attempted=attempted,blocked=blocked,invalid=invalid,duplicate=duplicate,
        rx_error=rx_error,echo_send_error=echo_send_error,socket_drops=drops,rcvbuf=rcvbuf,
        sent=pack_bits(sent),seen=pack_bits(seen),echoed=pack_bits(echoed),
        accepted=sum(by_tx),received=sum(by_rx),tx_by_s=by_tx,rx_by_s=by_rx,
        sent_times=sent_times,arrivals=arrivals,echo_times=echo_times,sample_oneway_by_s=lat)),flush=True)

def udp_result(a,b):
    tx,rx=(a,b) if a["tx"] else (b,a)
    assert tx["tx"] and not rx["tx"]
    for k in ("kind","direction","clock","gate_ns","size","pps","seconds","planned"):
        assert tx[k]==rx[k],(k,tx[k],rx[k])
    assert tx["clock"]==clock_receipt(),"shared monotonic time namespace differs"
    assert tx["attempted"]==tx["accepted"]+tx["blocked"]
    assert not tx["invalid"] and not rx["invalid"] and not tx["rx_error"] and not rx["rx_error"],"invalid datagram or socket read error"
    offered,seen=map(lambda row:int.from_bytes(unpack_bits(row[0][row[1]]),"little"),((tx,"sent"),(rx,"seen")))
    assert offered.bit_count()==tx["accepted"] and seen.bit_count()==rx["received"]
    assert not seen&~offered,"unoffered sequence reached receiver"
    r=dict(kind=tx["kind"],direction=tx["direction"],size=tx["size"],pps=tx["pps"],expected=tx["planned"],attempted=tx["attempted"],accepted=tx["accepted"],received=rx["received"],missing=tx["accepted"]-rx["received"],loss_pct=100*(tx["accepted"]-rx["received"])/max(1,tx["accepted"]),
          generator_skipped=tx["planned"]-tx["attempted"],blocked=tx["blocked"],offer_qualified=tx["accepted"]>=.95*tx["planned"],receiver_socket_drops=rx["socket_drops"],sender_socket_drops=tx["socket_drops"],
          duplicates=rx["duplicate"],tx_by_s=tx["tx_by_s"],rx_by_s=rx["rx_by_s"],clock=tx["clock"])
    if tx["kind"] not in ("voice","direct"):
        r["oneway_sampled_by_s"]=[percentiles(x) for x in rx["sample_oneway_by_s"]]
        r["oneway_sampled"]=percentiles([x for a in rx["sample_oneway_by_s"] for x in a])
        r["window_mbps"]=sum(rx["rx_by_s"][:LOAD_S])*tx["size"]*8/LOAD_S/1e6
        r["zero_receive_seconds"]=sum(x==0 for x in rx["rx_by_s"][:LOAD_S])
        return r
    st={int(i):v for i,v in tx["sent_times"].items()}
    seen_times={int(i):v for i,v in rx["arrivals"].items()}
    echo={int(i):v for i,v in tx["echo_times"].items()}
    assert len(st)==tx["accepted"] and len(seen_times)==rx["received"]
    assert set(seen_times)<=set(st) and set(echo)<=set(seen_times)
    assert all(st[i]==s and a>=s for i,(s,a) in seen_times.items())
    assert all(st[i]==s and t>=seen_times[i][1] for i,(s,t) in echo.items())
    gate=tx["gate_ns"];pps=tx["pps"]
    def classify(i,start,seconds):return start*pps<=i<(start+seconds)*pps
    idle=[a-st[i] for i,(s,a) in seen_times.items() if classify(i,0,PRE_S)]
    idle_rtt=[t-st[i] for i,(s,t) in echo.items() if classify(i,0,PRE_S)]
    base=stat.median(idle) if idle else None;base_rtt=stat.median(idle_rtt) if idle_rtt else None
    phases={}
    for label,offset,duration in (("idle",0,PRE_S),("pressure",PRE_S,LOAD_S),("recovery",PRE_S+LOAD_S,POST_S)):
        ids=sorted(i for i in st if classify(i,offset,duration));received=[i for i in ids if i in seen_times]; echoes=[i for i in ids if i in echo]
        ow=[seen_times[i][1]-st[i] for i in received];rt=[echo[i][1]-st[i] for i in echoes]
        miss=run=longest=0
        for i in ids:
            if i not in seen_times:miss+=1;run+=1;longest=max(longest,run)
            else:run=0
        arrivals=sorted(seen_times[i][1] for i in received)
        bounds=[gate+offset*1_000_000_000]+[t for t in arrivals if gate+offset*1e9<=t<=gate+(offset+duration)*1e9]+[gate+(offset+duration)*1_000_000_000]
        echo_run=echo_longest=0
        for i in ids:
            if i not in echo:echo_run+=1;echo_longest=max(echo_longest,echo_run)
            else:echo_run=0
        echo_arrivals=sorted(echo[i][1] for i in echoes)
        eb=[gate+offset*1_000_000_000]+[t for t in echo_arrivals if gate+offset*1e9<=t<=gate+(offset+duration)*1e9]+[gate+(offset+duration)*1_000_000_000]
        late=[max(0,st[i]-(gate+i*1_000_000_000//pps)) for i in ids]
        reverse=[echo[i][1]-seen_times[i][1] for i in echoes]
        bins=lambda values:[sum(a*1e6<=x<b*1e6 for x in values) for a,b in ((0,250),(250,400),(400,550),(550,650),(650,750),(750,850),(850,1000),(1000,2000))]
        phases[label]=dict(reverse_conditional=percentiles(reverse),fwd_latency_bins=bins(ow),reverse_latency_bins=bins(reverse),rtt_latency_bins=bins(rt),fwd_interior_max_gap_ms=max((b-a for a,b in zip(arrivals,arrivals[1:])),default=0)/1e6,echo_interior_max_gap_ms=max((b-a for a,b in zip(echo_arrivals,echo_arrivals[1:])),default=0)/1e6,exact_rtt_over450_or_missing=len(ids)-sum(v<=450*1e6 for v in rt),exact_rtt_over500_or_missing=len(ids)-sum(v<=500*1e6 for v in rt),echo_missing=len(ids)-len(echoes),reverse_missing_given_received=len(received)-len(echoes),longest_echo_missing_accepted=echo_longest,max_echo_gap_ms=max((b-a for a,b in zip(eb,eb[1:])),default=0)/1e6,generator_lateness_ms=percentiles(late),planned=duration*pps,accepted=len(ids),received=len(received),echoed=len(echoes),missing=miss,
            generator_missed=duration*pps-len(ids),loss_pct=100*miss/max(1,len(ids)),longest_consecutive_missing_accepted=longest,
            max_receive_gap_ms=max((b-a for a,b in zip(bounds,bounds[1:])),default=0)/1e6,
            one_way=percentiles(ow),rtt=percentiles(rt),ow_samples=len(ow),rtt_samples=len(rt),
            deadline_miss={str(ms):None if base is None else len(ids)-sum(seen_times[i][1]-st[i]<=base+ms*1e6 for i in received) for ms in (50,100,150)},
            rtt_deadline_miss={str(ms):None if base_rtt is None else len(ids)-sum(echo[i][1]-st[i]<=base_rtt+ms*1e6 for i in echoes) for ms in (50,100,150)})
    r["phases"]=phases;r["idle_baseline_oneway_ms"]=base/1e6 if base is not None else None;r["idle_baseline_rtt_ms"]=base_rtt/1e6 if base_rtt is not None else None
    r["echo_send_errors"]=rx["echo_send_error"]
    return r

def tcp_app(role,lease,gatefile,token):
    def task(i,s=None):
        with (s if s is not None else socket.socket()) as conn:
            send=(role=="client")== (i<UP_FLOWS)
            if role=="client":
                conn.settimeout(35);conn.bind((lease,0));conn.connect((HOST,PORT+i))
            os.write(1,(f"TCP_CONNECTED {i}\n").encode("ascii"))
            gatepath=P(gatefile);end=time.monotonic()+100
            while not gatepath.exists():
                assert time.monotonic()<end,"TCP gate absent"
                time.sleep(.02)
            gate=int(gatepath.read_text())+PRE_S*1_000_000_000
            return tcp_io(conn,send,gate,LOAD_S,token+str(i),(TCP_FIXED_UP_BPS if i<UP_FLOWS else TCP_FIXED_DOWN_BPS) if RATE_MODE=="fixed" and send else 0)
    with cf.ThreadPoolExecutor(max_workers=FLOWS) as pool:
        if role=="origin":
            listeners=[]
            for i in range(FLOWS):
                s=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);s.bind((HOST,PORT+i));s.listen(1);s.settimeout(40);listeners.append(s)
            print("APP_READY",flush=True)
            fs=[pool.submit(task,i,s.accept()[0]) for i,s in enumerate(listeners)]
            for s in listeners:s.close()
        else:
            fs=[pool.submit(task,i) for i in range(FLOWS)]
        print("APP_RESULT "+json.dumps(dict(role=role,flows=[f.result() for f in fs],clock=clock_receipt())),flush=True)
def short_app(role,lease,token,count):
    port=18501
    def expected(i):return hashlib.shake_256((token+":"+str(i)).encode()).digest(128)
    def response(b):return hashlib.shake_256(b+b"reply").digest(4096)
    def receive_eof(s,n):
        out=bytearray()
        while len(out)<=n:
            b=s.recv(n+1-len(out))
            if not b:return bytes(out),True
            out+=b
        return bytes(out),False
    if role=="origin":
        with socket.socket() as listener:
            listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);listener.bind((HOST,port));listener.listen(count);listener.settimeout(.5)
            print("SHORT_READY",flush=True);end=time.monotonic()+16;results=[]
            def handle(s):
                with s:
                    s.settimeout(10)
                    try:
                        data,eof=receive_eof(s,128);i=next((i for i in range(count) if data==expected(i)),None)
                        if i is None or not eof:return dict(exact=False)
                        s.sendall(response(data));s.shutdown(socket.SHUT_WR);return dict(exact=True,i=i,sha=hashlib.sha256(data).hexdigest())
                    except OSError as e:return dict(exact=False,error=repr(e))
            with cf.ThreadPoolExecutor(max_workers=count) as pool:
                fs=[]
                while len(fs)<count and time.monotonic()<end:
                    try:s,_=listener.accept()
                    except socket.timeout:continue
                    fs.append(pool.submit(handle,s))
                results=[f.result() for f in fs]
            print("SHORT_RESULT "+json.dumps(results),flush=True)
    else:
        origin=now()
        def call(i):
            sleep_until(origin+i*250_000_000);started=now()
            try:
                with socket.create_connection((HOST,port),timeout=10,source_address=(lease,0)) as s:
                    s.settimeout(10);data=expected(i);s.sendall(data);s.shutdown(socket.SHUT_WR);got,eof=receive_eof(s,4096)
                    return dict(i=i,exact=eof and got==response(data),elapsed_ns=now()-started,sha=hashlib.sha256(data).hexdigest())
            except OSError as e:return dict(i=i,exact=False,error=repr(e),elapsed_ns=now()-started)
        with cf.ThreadPoolExecutor(max_workers=count) as pool:results=list(pool.map(call,range(count)))
        print("SHORT_RESULT "+json.dumps(results),flush=True)
def read(p):
    try:return P(p).read_text(errors="replace")
    except OSError:return ""
def pairs(txt):
    r={}
    for l in txt.splitlines():
        a=l.replace(":"," ").split()
        if len(a)>1:
            try:r[a[0]]=int(a[1])
            except ValueError:pass
    return r
def proc_stat(p):
    t=read(p).rsplit(")",1)
    if len(t)<2:return {}
    f=t[1].split()
    return dict(ticks=int(f[11])+int(f[12]),user=int(f[11]),system=int(f[12]),starttime=int(f[19]),rss_pages=int(f[21]),cpu=int(f[36]))
def sample_proc(pid):
    d=P("/proc")/str(pid)
    stat=proc_stat(d/"stat")
    if not stat:return None
    status=pairs(read(d/"status"))
    roll=pairs(read(d/"smaps_rollup"))
    if not roll:return None
    fd=collections_count_fd(d/"fd")
    return dict(pid=pid,stat=stat,status={k:status.get(k) for k in ("VmRSS","VmHWM","VmSize","VmData","RssAnon","RssFile","RssShmem","VmSwap","Threads","FDSize")},smaps=roll,
        threads={t.name:dict(comm=read(t/"comm").strip(),**proc_stat(t/"stat")) for t in (d/"task").glob("[0-9]*") if proc_stat(t/"stat")},
        fd=fd,sockstat=read(d/"net/sockstat"),sockstat6=read(d/"net/sockstat6"),packet_sockets=read(d/"net/packet"),netdev=read(d/"net/dev"))
def collections_count_fd(path):
    r={}
    for p in path.glob("*"):
        try:v=os.readlink(p)
        except OSError:continue
        k="socket" if v.startswith("socket:") else "anon_inode" if v.startswith("anon_inode:") else "tun" if "/dev/net/tun" in v else "memfd" if "memfd:" in v else "other"
        r[k]=r.get(k,0)+1
    return r

PAIR=os.environ.get('H3302_PAIR','retx')
MIDDLE_FLAG='WBD_H3271_MIDDLE_ADMISSION'
def cpu_masks(variant):
    available=sorted(os.sched_getaffinity(0))
    assert len(available)>=3,available
    group_map={}
    for cpu in available:
        top=P(f"/sys/devices/system/cpu/cpu{cpu}/topology")
        sib=read(top/"thread_siblings_list").strip()
        group_map.setdefault(sib or "unknown-"+str(cpu),[]).append(cpu)
    groups=list(group_map.values())
    known=all(not k.startswith("unknown-") for k in group_map)
    # Keep both A/B arms' affinity identical. Independent dual-client CPU
    # only qualifies when client2 + server1 + app1 physical groups exist.
    dual=PAIR!="fallback" and known and len(groups)>=4
    independent_one=known and len(groups)>=3
    if dual:
        client=[groups[0][0],groups[2][0]];server=[groups[1][0]]
        apps=[g[0] for g in groups if g[0] not in client+server]
    elif independent_one:
        client=[groups[0][0]];server=[groups[1][0]];apps=[g[0] for g in groups[2:]]
    else:
        # Legacy x64 topology: one client and one server representative,
        # app remaining logical CPUs. Only retrans pair mechanism A/B here.
        client=[available[0]]
        server=[next((g[0] for g in groups if client[0] not in g),available[1])]
        apps=[c for c in available if c not in client+server]
    assert apps and not set(client)&set(server) and not set(apps)&set(client+server)
    overlap=any(any(c in g for c in client+server) and any(a in g for a in apps) for g in groups)
    return {"native":{"client":client,"server":server},"apps":apps,"allowed":available,
            "physical_groups":groups,"topology_known":known,"app_smt_overlap":overlap,
            "pressure_owner":"client","test_bulk_sender":"client" if DIRECTION=="up" else "server",
            "dual_independent_qualified":dual,"one_core_fallback":not dual,
            "pair_only_reason":None if dual else ("requested_fallback" if PAIR=="fallback" else "insufficient_independent_physical_groups")}
def cpu_summary(samples,q):
    out={"samples":len(samples),"window_s":0,"core_intervals":{},"workers":{},"qdisc_delta":{}}
    if len(samples)<2:return out
    first,last=samples[0],samples[-1];span=(last["monotonic_ns"]-first["monotonic_ns"])/1e9
    out["window_s"]=span
    flow_bytes=sum(f["window_bytes"] for f in q.get("flows",[]))
    bulk_bytes=sum(sum(u["rx_by_s"][:LOAD_S])*u["size"] for u in q.get("udp",{}).values() if u["kind"]=="bulk")
    voice_bytes=sum(u["phases"]["pressure"]["received"]*u["size"] for u in q.get("udp",{}).values() if u["kind"]=="voice")
    gib=(flow_bytes+bulk_bytes+voice_bytes)/2**30
    out["delivery_GiB"]=gib
    for role in ("server","client"):
        dt=(last["process"][role]["stat"]["ticks"]-first["process"][role]["stat"]["ticks"])/HZ
        out[role]={"cpu_s":dt,"cores":dt/span if span else None,"cpu_s_GiB":dt/gib if gib else None}
        a,b=first["process"][role].get("wan0",{}),last["process"][role].get("wan0",{})
        if a and b:out[role]["wan_outer"]={k:b[k]-a[k] for k in a if k in b}
    def core_rows(x):
        return {a[0]:list(map(int,a[1:9])) for a in (l.split() for l in x["host_cpu"].splitlines()) if a and re.fullmatch(r"cpu[0-9]+",a[0])}
    def parts(row):
        return {k:{"busy_pct":v["busy_pct"],"softirq_pct":v["softirq_pct"],"steal_pct":v["steal_pct"],"ge95":sum(x>=95 for x in v["busy_pct"])} for k,v in row.items()}
    core={}
    apps={}
    for a,b in zip(samples,samples[1:]):
        dt=(b["monotonic_ns"]-a["monotonic_ns"])/1e9
        if dt<.4:continue
        x,y=core_rows(a),core_rows(b)
        for k,v in x.items():
            if k not in y:continue
            d=[n-m for m,n in zip(v,y[k])];t=sum(d)
            if t<=0:continue
            z=core.setdefault(k,{"busy_pct":[],"softirq_pct":[],"steal_pct":[]})
            z["busy_pct"].append(100*(t-d[3]-d[4])/t);z["softirq_pct"].append(100*d[6]/t);z["steal_pct"].append(100*d[7]/t)
        for role in ("server","client"):
            for tid,v in b["process"][role]["threads"].items():
                old=a["process"][role]["threads"].get(tid)
                if not old or old["starttime"]!=v["starttime"]:continue
                k=f"{role}:{v['comm']}:{tid}"
                z=out["workers"].setdefault(k,{"pct":[],"allowed":v.get("allowed"),"last_cpu":[]})
                z["pct"].append(100*(v["ticks"]-old["ticks"])/HZ/dt)
                if v["cpu"] not in z["last_cpu"]:z["last_cpu"].append(v["cpu"])
        for name,v in b.get("apps",{}).items():
            old=a.get("apps",{}).get(name)
            if not old or old.get("starttime")!=v.get("starttime") or not v:continue
            apps.setdefault(name,[]).append(100*(v["ticks"]-old["ticks"])/HZ/dt)
    out["core_intervals"]=parts(core)
    out["generator_intervals"]={k:{"avg_pct":sum(v)/len(v),"max_pct":max(v),"ge95":sum(x>=95 for x in v)} for k,v in apps.items() if v}
    for v in out["workers"].values():
        pct=v["pct"];v["avg_pct"]=sum(pct)/len(pct);v["ge95"]=sum(x>=95 for x in pct)
    for dev in ("rc0","rs0"):
        if dev not in first.get("qdisc",{}) or dev not in last.get("qdisc",{}):continue
        def qdisc(x):return next((row for row in x["qdisc"][dev] if row.get("root")),{})
        a,b=qdisc(first),qdisc(last)
        out["qdisc_delta"][dev]={k:b.get(k,0)-a.get(k,0) for k in ("bytes","packets","drops","overlimits","requeues")}
        out["qdisc_delta"][dev]["options"]=b.get("options",{})
        out["qdisc_delta"][dev]["peak_qlen"]=max(qdisc(x).get("qlen",0) for x in samples if dev in x.get("qdisc",{}))
    return out
def runner(root,out,product,built,mode,condition,variant,arm,caps,switches):
    out.mkdir(parents=True,exist_ok=True)
    assert mode in ("normal","fixed","auto","game2","game2-fec","game4","game4-fec") and condition=="ge" and variant in ("0","1")
    assert SCHED=="flow-fair" and DIRECTION in ("up","down") and not PRESSURE and FLOWS==0
    r=dict(product_source=product,binary_source=built,mode=mode,condition=condition,ge=GE,variant=variant,direction=DIRECTION,scheduler=SCHED,pressure=PRESSURE,cycles=[],errors=[],stop={},stage_markers=[],samples_file="samples.jsonl",clock=clock_receipt(),expected_flags={role:({PACKET_STATS:"1","WBD_H3303_DIAG":"1",RAW_FLAG:"1"} if variant=="1" else {PACKET_STATS:"1","WBD_H3303_DIAG":"1"}) for role in ("client","server")},grade=GRADE,requested_backend="raw" if variant=="1" else "l4")
    r["pair"]=PAIR
    r["cpu_arm"]=arm
    r["h3319_switches"]=switches
    sender="client" if DIRECTION=="up" else "server"
    for role in ("client","server"):
        r["expected_flags"][role].update(switches)
    r["cpu_quota"]={"period_usec":4000,"requested_cores":caps,"roles":{},"scope":"whole native process; formal pressure window only"}
    r["rate_mode"]=RATE_MODE
    r["actual_single_direction_bulk"]=None
    assert PAIR=="audit"
    
    procs={};created=[];links=[];secret=tempfile.TemporaryDirectory(prefix="h3283-private-");tmp=P(secret.name)
    tag=secrets.token_hex(3);names={k:"h3283-"+k+"-"+tag for k in "csro"}
    phase="setup";sampler_stop=threading.Event();sampler=None;lease=None;log_threads=[]
    env={k:v for k,v in os.environ.items() if not k.startswith(("WBD_","MALLOC_")) and k not in ("GODEBUG","GOGC","GOMEMLIMIT","LD_PRELOAD")};env["LD_LIBRARY_PATH"]=str(root)
    # Standard Go runtime GC observation only; no GOGC, GOMEMLIMIT, forced GC
    # or allocator trim. gctrace shows Go live bytes when an actual GC occurs.
    native_env={role:{**env,**r['expected_flags'][role]} for role in ('client','server')}
    masks=cpu_masks(variant);r["cpu_masks"]=masks
    cgline=next((l.split(":",2)[2] for l in read("/proc/self/cgroup").splitlines() if l.startswith("0::")),"/")
    cg=P("/sys/fs/cgroup")/cgline.lstrip("/")
    role_cgroups={}
    def cg_snapshot(role):
        c=role_cgroups[role]
        return {"cpu_max":read(c/"cpu.max").strip(),"stat":pairs(read(c/"cpu.stat")),"procs":read(c/"cgroup.procs").split(),"threads":read(c/"cgroup.threads").split()}
    def set_caps(active):
        for role,c in role_cgroups.items():
            quota=caps.get(role) if active else None
            val=f"{max(1000,round(quota*4000)) if quota is not None else 'max'} 4000"
            (c/"cpu.max").write_text(val+"\n")
            assert read(c/"cpu.max").strip()==val,(role,val)
            r["cpu_quota"]["roles"].setdefault(role,{})["cap" if active else "released"]=cg_snapshot(role)
    def call(at,*args,check=True,timeout=15):
        return sp.run((["ip","netns","exec",names[at]] if at else [])+list(map(str,args)),capture_output=True,text=True,check=check,timeout=timeout,env=env)
    def start(key,at,*args,native=False):
        command=["ip","netns","exec",names[at],"taskset","-c",",".join(map(str,masks["native"][key] if native else masks["apps"]))]+list(map(str,args))
        if native:
            p=sp.Popen(command,stdout=sp.PIPE,stderr=sp.STDOUT,env=native_env[key])
            def capture():
                with (out/(key+".log")).open("wb",buffering=0) as raw, (out/(key+"-events.jsonl")).open("w",buffering=1) as timed:
                    for b in iter(p.stdout.readline,b""):
                        raw.write(b);timed.write(json.dumps(dict(monotonic_ns=now(),epoch_ns=time.time_ns(),phase=phase,line=b.decode(errors="replace").rstrip()))+"\n")
            t=threading.Thread(target=capture,daemon=True);t.start();log_threads.append(t)
            procs[key]=p
        else:
            with (out/(key+".log")).open("w") as log:procs[key]=sp.Popen(command,stdout=log,stderr=sp.STDOUT,env=env)
        return procs[key]
    def log(key):return read(out/(key+".log"))
    def wait(key,marker,t=30):
        for _ in range(t*10):
            if marker in log(key):return
            if procs[key].poll() is not None:raise RuntimeError(key+" exited "+log(key)[-1000:])
            time.sleep(.1)
        raise RuntimeError(key+" ready timeout "+marker)
    def ping_summary(t):
        values=[float(v) for v in re.findall(r"time[=<]([0-9.]+) ms",t)]
        m=re.search(r"(\d+) packets transmitted, (\d+) received",t)
        return dict(sent=int(m.group(1)) if m else None,received=int(m.group(2)) if m else len(values),first_ms=values[0] if values else None,**percentiles([int(x*1e6) for x in values]))
    def ping_now(key):
        p=call("c","ping","-n","-c","10","-i","0.5","-w","15","10.66.0.1",timeout=18,check=False)
        (out/(key+".log")).write_text(p.stdout+p.stderr);return ping_summary(p.stdout)
    def short_window(key,ip):
        token=secrets.token_hex(8);count=8
        o=start("short-origin-"+key,"o",sys.executable,"-u",SELF,"short","origin",ip,token,count);wait("short-origin-"+key,"SHORT_READY",4)
        c=start("short-client-"+key,"c",sys.executable,"-u",SELF,"short","client",ip,token,count)
        for p in (o,c):p.wait(timeout=32)
        x,y=[json.loads(next(l[len("SHORT_RESULT "):] for l in log(n).splitlines() if l.startswith("SHORT_RESULT "))) for n in ("short-origin-"+key,"short-client-"+key)]
        valid={q["i"]:q["sha"] for q in x if q.get("exact")}
        exact=[q for q in y if q.get("exact") and valid.get(q["i"])==q["sha"]]
        return dict(attempts=count,exact=len(exact),by_2s=sum(q["elapsed_ns"]<=2e9 for q in exact),by_5s=sum(q["elapsed_ns"]<=5e9 for q in exact),first_ms=next((q["elapsed_ns"]/1e6 for q in exact if q["i"]==0),None),**percentiles([q["elapsed_ns"] for q in exact]),client_rows=y,origin_rows=x)
    def stop(key):
        p=procs.get(key)
        if p is None:return None
        if p.poll() is None:p.terminate()
        try:return p.wait(timeout=20)
        except sp.TimeoutExpired:p.kill();p.wait();return "FORCED"
    def pair(left,right,a,b,lip,rip):
        x,y="x"+a+tag,"y"+b+tag
        call(None,"ip","link","add",x,"type","veth","peer","name",y);links.extend([x,y])
        for l,n,dev,ip in ((x,left,a,lip),(y,right,b,rip)):
            call(None,"ip","link","set",l,"netns",names[n]);links.remove(l)
            call(n,"ip","link","set",l,"name",dev);call(n,"ip","addr","add",ip,"dev",dev);call(n,"ip","link","set",dev,"up")
            call(n,"ethtool","-K",dev,"gro","off","gso","off","tso","off")
    def samples():
        with (out/"samples.jsonl").open("w",buffering=1) as f:
            deadline=time.monotonic()
            while not sampler_stop.is_set():
                t=now()
                try:
                    p={role:{"stat":proc_stat(f"/proc/{procs[role].pid}/stat"),"threads":{t.name:dict(comm=read(t/"comm").strip(),**proc_stat(t/"stat")) for t in P(f"/proc/{procs[role].pid}/task").glob("[0-9]*") if proc_stat(t/"stat")}} for role in ("server","client") if role in procs and procs[role].poll() is None}
                    for role,v in p.items():
                        v["affinity"]=sorted(os.sched_getaffinity(procs[role].pid))
                        if role in role_cgroups:
                            v["cpu_cgroup"]=cg_snapshot(role)
                            v["cpu_cgroup_membership"]=read(f"/proc/{procs[role].pid}/cgroup").strip()
                        wan=next((line.split(":",1)[1].split() for line in read(f"/proc/{procs[role].pid}/net/dev").splitlines() if line.strip().startswith("wan0:")),None)
                        if wan:v["wan0"]={k:int(wan[i]) for k,i in (("rx_bytes",0),("rx_packets",1),("rx_drops",3),("tx_bytes",8),("tx_packets",9),("tx_drops",11))}
                        for tid,vv in v["threads"].items():
                            try:vv["allowed"]=sorted(os.sched_getaffinity(int(tid)))
                            except OSError:pass
                    x=dict(monotonic_ns=t,epoch_ns=time.time_ns(),phase=phase,process=p,host_cpu=read("/proc/stat").split("intr")[0],softnet=read("/proc/net/softnet_stat"),psi=read("/proc/pressure/cpu"),
                           apps={k:proc_stat(f"/proc/{proc.pid}/stat") for k,proc in procs.items() if k not in ("server","client") and proc.poll() is None},
                           qdisc={dev:json.loads(call("r","tc","-s","-j","qdisc","show","dev",dev).stdout) for dev in ("rc0","rs0")},host_mem=pairs(read("/proc/meminfo")),
                           cgroup=dict(path=str(cg),memory_current=read(cg/"memory.current").strip(),memory_stat=pairs(read(cg/"memory.stat")),memory_events=pairs(read(cg/"memory.events")),cpu=pairs(read(cg/"cpu.stat"))))
                    f.write(json.dumps(x)+"\n")
                except Exception as e:f.write(json.dumps(dict(monotonic_ns=t,phase=phase,error=repr(e)))+"\n")
                deadline+=1
                sampler_stop.wait(max(0,deadline-time.monotonic()))
    def link_snapshot():
        stamp=now()
        devices={}
        for n,dev in (("c","wan0"),("r","rc0"),("r","rs0"),("s","wan0")):
            link=json.loads(call(n,"ip","-s","-j","link","show","dev",dev).stdout)[0]
            devices[n+"/"+dev]=dict(stats=link.get("stats64",link.get("stats",{})),qdisc=json.loads(call(n,"tc","-s","-j","qdisc","show","dev",dev).stdout),filter=json.loads(call(n,"tc","-j","filter","show","dev",dev).stdout),outer_filter=json.loads(call(n,"tc","-s","-j","filter","show","dev",dev,"parent","1:").stdout) if GE==20 and n=="r" else [])
        return dict(begin_ns=stamp,end_ns=now(),devices=devices,softnet=read("/proc/net/softnet_stat"),host_cpu=read("/proc/stat").split("intr")[0],softirqs=read("/proc/softirqs"))
    def mark(label,snapshot=False):
        nonlocal phase
        phase=label;r["stage_markers"].append(dict(phase=label,monotonic_ns=now(),epoch_ns=time.time_ns()))
        snap_q={dev:json.loads(call("r","tc","-s","-j","qdisc","show","dev",dev).stdout) for dev in ("rc0","rs0")} if "r" in created else {}
        r.setdefault("stage_qdisc",{})[label]=snap_q
        if label in ("pressure","recovery","post-drain"):r.setdefault("h3320_link",{})[label]=link_snapshot()
        save(out/"receipt.json",r)
    try:
        for n in names:
            call(None,"ip","netns","add",names[n]);created.append(n);call(n,"ip","link","set","lo","up")
        pair("c","r","wan0","rc0","10.25.2.2/30","10.25.2.1/30")
        pair("s","r","wan0","rs0","10.25.1.2/30","10.25.1.1/30")
        pair("s","o","lan","origin","10.90.0.1/24",HOST+"/24")
        call("r","sysctl","-qw","net.ipv4.ip_forward=1");call("r","iptables","-P","FORWARD","ACCEPT")
        call("c","ip","route","add","10.25.1.0/30","via","10.25.2.1")
        call("s","ip","route","add","10.25.2.0/30","via","10.25.1.1")
        call("o","ip","route","add","10.66.0.0/24","via","10.90.0.1")
        call("s","sysctl","-qw","net.ipv4.ip_forward=1")
        call("s","iptables","-P","FORWARD","DROP")
        for a,b in (("lan","wbds0"),("wbds0","lan")):call("s","iptables","-A","FORWARD","-i",a,"-o",b,"-j","ACCEPT")
        for n,flag in (("c","--dport"),("s","--sport")):call(n,"iptables","-A","OUTPUT","-o","wan0","-p","tcp",flag,"443","--tcp-flags","RST","RST","-j","DROP")
        r["underlay_ping"]=call("c","ping","-c","2","-W","2","10.25.1.2").stdout
        r["topology"]={n:dict(route=call(n,"ip","route").stdout,qdisc=call(n,"tc","-j","qdisc","show").stdout) for n in names}
        # Match current kernel defaults; do not inflate socket buffers/sysctl.
        (tmp/"users.json").write_text(json.dumps({"memory":secrets.token_hex(20)}));(tmp/"users.json").chmod(0o600)
        (tmp/"pw").write_text(json.loads((tmp/"users.json").read_text())["memory"]);(tmp/"pw").chmod(0o600)
        call("s","openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",tmp/"key.pem","-out",tmp/"cert.pem","-subj","/CN=h3283.example.test","-addext","subjectAltName=DNS:h3283.example.test")
        call("s",root/"wbd-v4-server","--init-route-key-file",tmp/"route.hex")
        common=["--outer-repair","off","--server-name","h3283.example.test","--route-key-hex-file",tmp/"route.hex","--outer-mtu",1460,"--mode",{"normal":"normal","fixed":"fec-fixed","auto":"fec-auto","game2":"game2","game2-fec":"game2","game4":"game4","game4-fec":"game4"}[mode]]+(["--fec-profile",str(GRADE)] if mode=="fixed" else ["--game-fec","fixed"+str(GRADE) if mode.endswith("-fec") else "off"] if mode.startswith("game") else [])
        s=start("server","s",root/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.25.1.2","--local-port",443,"--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--lease-pool","10.66.0.128/25","--users-file",tmp/"users.json","--tls-cert",tmp/"cert.pem","--tls-key",tmp/"key.pem","--full-cone=false",*common,native=True)
        wait("server","V4_PUBLIC_GAME_MULTI_SERVER_READY role=server" if mode.startswith("game") else "V4_PUBLIC_MULTI_SERVER_READY role=server")
        sampler=threading.Thread(target=samples,daemon=True);sampler.start()
        mark("server-cold");time.sleep(1)
        c=start("client","c",root/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.25.2.2","--local-port",44100,"--peer-ip","10.25.1.2","--peer-port",443,"--tun-name","wbdc0","--username","memory","--password-file",tmp/"pw","--auto-ip","--installation-id-file",tmp/"install","--tls-ca-pem",tmp/"cert.pem","--tls-verify-server","--rotation-interval","30s","--rotation-jitter","0s",*common,"--client-priority","normal","--packet-scheduler",SCHED,native=True)
        wait("client","V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if mode.startswith("game") else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client")
        lease=next(x["local"] for x in json.loads(call("c","ip","-j","-4","addr","show","dev","wbdc0").stdout)[0]["addr_info"] if x["family"]=="inet")
        wait("server","H3281_LEASE_ROUTE_MTU_PUBLISHED lease="+lease)
        call("c","ip","route","replace",HOST+"/32","dev","wbdc0")
        call("c","ip","route","replace","10.66.0.1/32","dev","wbdc0")
        r["direct_underlay_route"]={n:call(n,"ip","route","get",ip).stdout for n,ip in (("c","10.25.1.2"),("s","10.25.2.2"))}
        assert all("dev wan0" in route and "wbd" not in route for route in r["direct_underlay_route"].values()),r["direct_underlay_route"]
        r["gateway_route"]=call("c","ip","route","get","10.66.0.1").stdout
        assert "dev wbdc0" in r["gateway_route"]
        r["lease"]=lease;r["pids"]={k:v.pid for k,v in (("server",s),("client",c))};r["starttimes"]={k:proc_stat(f"/proc/{v.pid}/stat")["starttime"] for k,v in (("server",s),("client",c))}
        # Independent kernel socket proof after authenticated native owner ready. The product's
        # AF_XDP carrier is TX-only; both real backends use scoped AF_PACKET/SOCK_DGRAM RX.
        r["owned_socket_proof"]={}
        for role,p in (("server",s),("client",c)):
            own=set()
            for fd in P(f"/proc/{p.pid}/fd").glob("*"):
                try:t=os.readlink(fd)
                except OSError:continue
                m=re.fullmatch(r"socket:\[(\d+)\]",t)
                if m:own.add(m[1])
            rawrows=[l for l in read(f"/proc/{p.pid}/net/raw").splitlines()[1:] if len(l.split())>9 and l.split()[9] in own]
            packrows=[l for l in read(f"/proc/{p.pid}/net/packet").splitlines()[1:] if l.split() and l.split()[-1] in own]
            r["owned_socket_proof"][role]={"raw":rawrows,"raw_ipproto255":any(row.split()[1].upper().endswith(":00FF") for row in rawrows),"packet":packrows,"af_packet":bool(packrows)}
        r["native_env"]={role:{k:v for k,v in (item.split("=",1) for item in read(f"/proc/{p.pid}/environ").split("\0") if "=" in item) if k.startswith(("WBD_","MALLOC_")) or k in ("GODEBUG","GOGC","GOMEMLIMIT","LD_PRELOAD")} for role,p in (("server",s),("client",c))}
        assert r["native_env"]==r["expected_flags"],r["native_env"]
        r["h3353_expected_gate"]="WBD_H3341_SHORT_REPAIR"
        expected_short=0 if arm.startswith("A-") else 1
        r["h3351_default_gates_absent"]=all(not (DEFAULT_GATES & set(actual)) if expected_short else ((DEFAULT_GATES & set(actual))=={"WBD_H3341_SHORT_REPAIR"} and actual.get("WBD_H3341_SHORT_REPAIR")=="0") for actual in r["native_env"].values())
        assert r["h3351_default_gates_absent"],r["native_env"]
        r["native_affinity"]={k:sorted(os.sched_getaffinity(v.pid)) for k,v in (("server",s),("client",c))}
        assert all(r["native_affinity"][k]==masks["native"][k] for k in ("client","server")) and r["native_affinity"]["server"]!=r["native_affinity"]["client"],r["native_affinity"]
        r["tun_readback"]={n:json.loads(call(n,"ip","-j","link","show","dev",dev).stdout) for n,dev in (("s","wbds0"),("c","wbdc0"))}
        r["route_readback"]=call("s","ip","-4","-o","-N","route","show","exact",lease+"/32").stdout
        if GE==20:
            for dev in ("rc0","rs0"):
                loss=[] if ('up' if dev=='rs0' else 'down')!=GE_DIR else ["loss","gemodel","7.10714%","25%","90%","0.1%"]
                if GE==20:
                    call("r","tc","qdisc","replace","dev",dev,"root","handle","1:","prio","bands","3","priomap",*(["0"]*16))
                    call("r","tc","qdisc","replace","dev",dev,"parent","1:2","handle","20:","netem","delay","200ms",*loss,"limit",262144)
                    # Only outer IPv4 TCP443 (all Game lanes), no direct UDP or other control route.
                    src,dst,port=("10.25.2.2","10.25.1.2","dst_port") if dev=="rs0" else ("10.25.1.2","10.25.2.2","src_port")
                    call("r","tc","filter","replace","dev",dev,"parent","1:","protocol","ip","pref","10","flower","skip_hw","ip_proto","tcp","src_ip",src,"dst_ip",dst,port,"443","classid","1:2")
            r["unlimited_underlay"]={dev:json.loads(call("r","tc","-s","-j","qdisc","show","dev",dev).stdout) for dev in ("rc0","rs0")}
            for dev,rows in r["unlimited_underlay"].items():
                rootrow,=[q for q in rows if q["kind"]=="netem"]
                if GE==20:
                    assert any(q.get("root") and q["kind"]=="prio" for q in rows),(dev,rows)
                    r.setdefault("outer_only_filters",{})[dev]=call("r","tc","-s","-j","filter","show","dev",dev,"parent","1:").stdout
                assert rootrow["kind"]=="netem" and rootrow["options"]["limit"]==262144 and (abs(rootrow["options"]["delay"]["delay"]-.2)<.001 if GE==20 else abs(rootrow["options"].get("delay",{}).get("delay",0))<.000001) and ("loss-gemodel" in rootrow["options"])==(('up' if dev=='rs0' else 'down')==GE_DIR) and not rootrow["options"].get("rate"),(dev,rows)
                assert not any(q["kind"] in ("tbf","htb","cake") for q in rows),rows

        else:
            r["unlimited_underlay"]=link_snapshot()
            assert all(all(q["kind"]=="noqueue" for q in v["qdisc"]) and not v["filter"] for v in r["unlimited_underlay"]["devices"].values()),r["unlimited_underlay"]
        r["cold_warmup_ping"]=ping_now("cold-first-ping")
        gatefile=tmp/"load-gate"
        token=secrets.token_hex(16)
        if FLOWS:
            start("tcp-origin","o",sys.executable,"-u",SELF,"tcp","origin",lease,gatefile,token);wait("tcp-origin","APP_READY",8)
            start("tcp-client","c",sys.executable,"-u",SELF,"tcp","client",lease,gatefile,token)
            # Connections are established by real applications before any formal
            # traffic. Early origin accept/readiness is not counted as delivery.
            ready_deadline=time.monotonic()+45
            while not all(set(re.findall(r"TCP_CONNECTED (\d+)",log(key)))=={str(i) for i in range(FLOWS)} for key in ("tcp-origin","tcp-client")):
                if any(procs[key].poll() is not None for key in ("tcp-origin","tcp-client")):raise RuntimeError("TCP exited before load gate")
                if time.monotonic()>=ready_deadline:raise RuntimeError("TCP readiness timeout")
                time.sleep(.1)
        specs=[("game-echo","voice","up",18510,int(os.environ["H3345_PPS"]),128,1)]
        for label,kind,direction,port,pps,size,burst in specs:
            nonce=secrets.token_hex(8)
            # Direct probe shares the actual WAN veth path but never the tunnel.
            origin_ns="s" if kind=="direct" else "o"
            origin_ip="10.25.1.2" if kind=="direct" else HOST
            client_ip="10.25.2.2" if kind=="direct" else lease
            for role,at,local,remote in (("origin",origin_ns,origin_ip,client_ip),("client","c",client_ip,origin_ip)):
                name=label+"-"+role
                start(name,at,sys.executable,"-u",SELF,"udp",role,local,remote,port,nonce,kind,direction,gatefile,pps,size,burst)
            for role in ("origin","client"):wait(label+"-"+role,"UDP_READY",8)
        rootcg=P("/sys/fs/cgroup")
        assert "cpu" in read(rootcg/"cgroup.subtree_control").split(),"cpu controller not delegated at cgroup-v2 root"
        for role in ("client","server"):
            c=rootcg/("h3318-"+tag+"-"+role)
            c.mkdir();role_cgroups[role]=c
            assert (c/"cpu.max").is_file()
            (c/"cpu.max").write_text("max 4000\n")
            (c/"cgroup.procs").write_text(str(procs[role].pid)+"\n")
            assert str(procs[role].pid) in cg_snapshot(role)["procs"]
        set_caps(True)
        gate=now()+2_000_000_000
        gtmp=gatefile.with_suffix(".tmp");gtmp.write_text(str(gate));gtmp.replace(gatefile)
        r["gate_ns"]=gate;r["pressure_gate_ns"]=gate+PRE_S*1_000_000_000
        sleep_until(gate);mark("prelude")
        sleep_until(gate+PRE_S*1_000_000_000)
        for role in role_cgroups:r["cpu_quota"]["roles"][role]["pressure_start"]=cg_snapshot(role)
        mark("pressure")
        sleep_until(gate+(PRE_S+10)*1_000_000_000)
        sleep_until(gate+(PRE_S+LOAD_S)*1_000_000_000)
        for role in role_cgroups:r["cpu_quota"]["roles"][role]["pressure_end"]=cg_snapshot(role)
        set_caps(False);mark("recovery")
        sleep_until(gate+TOTAL_S*1_000_000_000);mark("drain")
        app_keys=[k for k in procs if k not in ("server","client")]
        deadline=time.monotonic()+DRAIN_TIMEOUT_S
        for k in app_keys:procs[k].wait(timeout=max(.1,deadline-time.monotonic()))
        flows=[]
        if FLOWS:
            tr=[json.loads(next(l[len("APP_RESULT "):] for l in log(k).splitlines() if l.startswith("APP_RESULT "))) for k in ("tcp-origin","tcp-client")]
            assert tr[0]["clock"]==tr[1]["clock"]==r["clock"]
            for n,(u,v) in enumerate(zip(tr[0]["flows"],tr[1]["flows"])):
                tx,rx=(v,u) if n<UP_FLOWS else (u,v)
                assert tx["send"] and not rx["send"]
                target_bps=(TCP_FIXED_UP_BPS if n<UP_FLOWS else TCP_FIXED_DOWN_BPS) if RATE_MODE=="fixed" else 0
                assert tx["target_bps"]==target_bps
                flows.append(dict(flow=n,target_bps=target_bps,target_bytes=tx["target_bytes"],tx_bytes=tx["bytes"],tx_window_bytes=sum(tx["bins"][:LOAD_S]),tx_tail_bytes=tx["bins"][-1],tx_bins=tx["bins"],pace_sent_ticks=tx["pace_sent_ticks"],pace_missed_ticks=tx["pace_missed_ticks"],max_sendall_ms=tx["max_sendall_ms"],direction="up" if n<UP_FLOWS else "down",exact=tx["bytes"]==rx["bytes"] and tx["sha256"]==rx["sha256"] and tx["end"]==rx["end"]=="eof" and not tx["errors"] and not rx["errors"],bytes=rx["bytes"],window_bytes=sum(rx["bins"][:LOAD_S]),tail_bytes=rx["bins"][-1],sha256=rx["sha256"],tx_end=tx["end"],rx_end=rx["end"],tx_errors=tx["errors"],rx_errors=rx["errors"],rx_bins=rx["bins"],max_gap_ms=rx["max_gap_ms"],zero_receive_seconds=sum(v==0 for v in rx["bins"][:LOAD_S])))
        udps={}
        for label,*_ in specs:
            a,b=[json.loads(next(l[len("UDP_RESULT "):] for l in log(label+"-"+role).splitlines() if l.startswith("UDP_RESULT "))) for role in ("origin","client")]
            udps[label]=udp_result(a,b)
        r["cycles"]=[dict(gate_ns=gate,pressure_s=LOAD_S,prelude_s=PRE_S,recovery_s=POST_S,flows=flows,udp=udps,
            app_returncodes={k:procs[k].returncode for k in app_keys},ping=None,
            tcp_tx_mbps_by_direction={d:sum(f["tx_window_bytes"] for f in flows if f["direction"]==d)*8/LOAD_S/1e6 for d in ("up","down")},tcp_mbps=sum(f["window_bytes"] for f in flows)*8/LOAD_S/1e6,tcp_mbps_by_direction={d:sum(f["window_bytes"] for f in flows if f["direction"]==d)*8/LOAD_S/1e6 for d in ("up","down")},all_bulk_active_seconds=sum(all(f["rx_bins"][i]>0 for f in flows) for i in range(LOAD_S)) if flows else None)]
        mark("post-drain");r["post_idle_warmup_ping"]=ping_now("post-load-ping")
        r["phase"]="complete"
    except Exception as e:
        r["errors"].append(repr(e));r["traceback"]=traceback.format_exc()
    finally:
        for role,c in role_cgroups.items():
            try:(c/"cpu.max").write_text("max 4000\n")
            except OSError:pass
        sampler_stop.set()
        if sampler:sampler.join(timeout=5)
        for k in list(procs):
            if k not in ("server","client") and procs[k].poll() is None:stop(k)
        for k in ("client","server"):
            if k in procs and k not in r["stop"]:r["stop"][k]=stop(k)
        for role,c in role_cgroups.items():
            try:c.rmdir()
            except OSError as e:r["errors"].append("CPU cgroup cleanup "+repr(e))
        r["tun_removed"]={n:call(n,"ip","link","show","dev",dev,check=False).returncode!=0 for n,dev in (("s","wbds0"),("c","wbdc0")) if n in created}
        r["ns_cleanup"]={n:call(None,"ip","netns","del",names[n],check=False).returncode==0 for n in reversed(created)}
        for l in links:call(None,"ip","link","del",l,check=False)
        for t in log_threads:t.join(timeout=3)
        secret.cleanup()

        markers=("H3338_","H3332_","H3329_","WBD_M0_RAW_RX_PACKET_STATS","H3319_","H3317_","H3307_","H3302_","H3299_","H3297_","H3296_","H3289_","H3288_","WBD_M0_ARCH_L4_STOP","V4_ORIGINAL_GO_CLIENT_NATIVE_READY","V4_PUBLIC_FEC2_READBACK","V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE","V4_PUBLIC_GAME_FEC_APPLIED","H3286_GAME_RAW_","M0_GAME_M4_","WBD_M0_GAME_","V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY","V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE","V4_PUBLIC_GAME_FEC_APPLIED","V4_ORIGINAL_GO_GAME_NATIVE_READY","V4_PUBLIC_GAME_MULTI_SERVER_READY","H3271_MIDDLE_ADMISSION","H3221_SPARSE_UDP_ADMISSION","H3188_ELASTIC_RESERVE","WORK_MAILBOX","WORK_CREDIT","WORK_SOURCE","WORK_QUEUE","WBD_CLIENT_QOS","WBD_DUAL_RUST_TCP_OWNER","V4_PUBLIC_SHARED_TUN_STOP","V4_PUBLIC_MULTI_NATIVE_STOP_DRAINED","FEC_PRODUCT","FEC_EFFECTIVE","FEC2_READBACK","FEC_RECOVERY","FIXED_REPAIR_STOP","M4_","RAW_STALL")
        r["native_receipts"]={role:[l for l in log(role).splitlines() if any(k in l for k in markers)] for role in ("server","client")}
        phase_samples=[json.loads(l) for l in read(out/"samples.jsonl").splitlines() if l]
        q=r["cycles"][0] if len(r["cycles"])==1 else {}
        gate=r.get("pressure_gate_ns",0)
        load=[x for x in phase_samples if gate<=x.get("monotonic_ns",0)<=gate+LOAD_S*1_000_000_000 and all(x.get("process",{}).get(role) for role in ("server","client"))]
        r["load_sample_count"]=len(load)
        r["physical_sample_qualified"]=bool(load) and len(load)>=2 and all(x["process"][role].get("wan0") for x in load for role in ("client","server"))
        r["sample_qualification"]=bool(gate) and len(load)>=max(5,LOAD_S*.8) and all(p["stat"]["starttime"]==r["starttimes"][role] for x in load for role,p in x["process"].items())
        r["cpu_window"]=cpu_summary(load,q)
        r["h3338_clock_ticks_per_s"]=HZ
        r["h3338_cpu_seconds"]=[{"elapsed_ns":x["monotonic_ns"]-gate,"process":{role:{"cpu_ticks":v["stat"]["ticks"],"wan0":v.get("wan0",{})} for role,v in x["process"].items()}} for x in load]
        for role in role_cgroups:
            if len(load)<2:continue
            a,b=[x["process"][role].get("cpu_cgroup",{}) for x in (load[0],load[-1])]
            if not a or not b:continue
            expected=str(role_cgroups[role]).removeprefix("/sys/fs/cgroup")
            membership=all(x["process"][role].get("cpu_cgroup_membership")=="0::"+expected and str(r.get("pids",{}).get(role)) in x["process"][role]["cpu_cgroup"]["procs"] and len(x["process"][role]["cpu_cgroup"]["procs"])==1 and bool(set(x["process"][role]["threads"]) & set(x["process"][role]["cpu_cgroup"]["threads"])) for x in load)
            mismatch=[]
            for x in load:
                p=x["process"][role];cg=p["cpu_cgroup"];pid=str(r.get("pids",{}).get(role))
                if not (p.get("cpu_cgroup_membership")=="0::"+expected and pid in cg["procs"] and len(cg["procs"])==1 and bool(set(p["threads"]) & set(cg["threads"]))):
                    mismatch.append({"at_ns":x.get("monotonic_ns"),"expected_pid":pid,"expected_path":"0::"+expected,"actual_path":p.get("cpu_cgroup_membership"),"cgroup_procs":cg["procs"],"cgroup_threads":cg["threads"],"process_threads":list(p["threads"])})
            r["cpu_quota"]["roles"][role]["membership_mismatches"]=mismatch
            delta={k:b["stat"][k]-a["stat"].get(k,0) for k in b["stat"] if isinstance(b["stat"][k],int)}
            edge=r["cpu_quota"]["roles"][role]
            edge_delta={k:edge["pressure_end"]["stat"][k]-edge["pressure_start"]["stat"].get(k,0) for k in edge.get("pressure_end",{}).get("stat",{}) if isinstance(edge["pressure_end"]["stat"][k],int)}
            r["cpu_quota"]["roles"][role].update(load_delta=delta,pressure_delta=edge_delta,membership_exact=membership,load_cpu_max_first=a["cpu_max"],load_cpu_max_last=b["cpu_max"],throttled=edge_delta.get("nr_throttled",0)>0,cores=r["cpu_window"].get(role,{}).get("cores"))
        r["cpu_quota"]["membership_exact"]=len(r["cpu_quota"]["roles"])==2 and all(x.get("membership_exact") for x in r["cpu_quota"]["roles"].values())
        r["cpu_quota"]["requested_caps_bound"]=all(r["cpu_quota"]["roles"].get(k,{}).get("throttled",False) for k,v in caps.items() if v is not None)
        # Per-thread positive CPU tick delta with last_cpu is a sampled placement
        # witness, not proof all elapsed ticks ran there. Process >1 core proves
        # concurrent use independently of placement; report both.
        active={cpu:0 for cpu in masks["native"]["client"]}
        for a,b in zip(load,load[1:]):
            for tid,v in b["process"]["client"]["threads"].items():
                old=a["process"]["client"]["threads"].get(tid)
                if old and old["starttime"]==v["starttime"] and v["ticks"]>old["ticks"] and v["cpu"] in active:
                    active[v["cpu"]]+=1
        r["client_core_activity"]={"positive_tick_intervals_by_last_cpu":active,"both_mask_cpus_observed":len(active)==2 and all(active.values()),"mean_process_cores":r["cpu_window"].get("client",{}).get("cores"),"mean_process_above_one_core":(r["cpu_window"].get("client",{}).get("cores") or 0)>1.0,"meaning":"positive task tick delta attributed to last sampled CPU; not exact per-core residency"}
        r["cpu_idle_tail"]={}
        if gate:
            for label,start,end in (("prelude",gate-PRE_S*10**9,gate),("tail",gate+LOAD_S*10**9,gate+(LOAD_S+POST_S)*10**9)):
                selected=[x for x in phase_samples if start<=x.get("monotonic_ns",0)<=end and all(x.get("process",{}).get(role) for role in ("server","client"))]
                r["cpu_idle_tail"][label]=cpu_summary(selected,{})
        tx_role=masks["pressure_owner"];tx_mask=set(masks["native"][tx_role])
        affinity_rows=[v["allowed"] for x in load for v in x["process"][tx_role]["threads"].values() if v.get("allowed")]
        r["client_affinity_qualified"]=bool(affinity_rows) and all(set(allowed)<=tx_mask for allowed in affinity_rows) and all(set(x["process"][tx_role]["affinity"])==tx_mask for x in load)
        r["client_affinity_samples"]=len(load)
        rx_role="server"
        rx_mask=set(masks["native"][rx_role])
        rx_affinity=[v["allowed"] for x in load for v in x["process"][rx_role]["threads"].values() if v.get("allowed")]
        r["server_affinity_qualified"]=bool(rx_affinity) and all(set(a)<=rx_mask for a in rx_affinity) and all(set(x["process"][rx_role]["affinity"])==rx_mask for x in load)
        r["server_affinity_samples"]=len(load)
        r["qos_witness"]={}
        for role in ("client","server"):
            text=log(role);rows=r["native_receipts"][role]
            applied=[l for l in rows if "WBD_CLIENT_QOS_APPLIED" in l]
            carrier=mode.split("-")[0] if mode.startswith("game") else "normal"
            expect="server="+str(role=="server").lower()+" priority=0 small="+str(SCHED=="small-strict").lower()+" carrier="+carrier
            astart=[l for l in rows if "H3288_READY_QOS_START" in l]
            astop=[l for l in rows if "H3288_READY_QOS_STOP" in l]
            bstart=[l for l in rows if "H3288_STRICT_INGRESS_START" in l]
            bstop=[l for l in rows if "H3288_STRICT_INGRESS_STOP" in l]
            if SCHED=="small-strict":
                ae=all("enabled=0" in l for l in astart+astop)
                be=not bstop and all("enabled=0" in l and "role="+role in l for l in bstart)
            else:
                ae=not any("enabled=1" in l for l in astart+astop)
                be=not (bstart or bstop)
            cstart=[l for l in rows if "H3288_BULK_PRESSURE_START" in l]
            cstop=[l for l in rows if "H3288_BULK_PRESSURE_STOP" in l]
            cctrl_start=[l for l in rows if "H3288_BULK_CONTROL_START" in l]
            cctrl_stop=[l for l in rows if "H3288_BULK_CONTROL_STOP" in l]
            cctrl_other=[l for l in rows if "H3288_BULK_CONTROL_" in l]
            dstart=[l for l in rows if "H3288_SPARSE_ISOLATION_START" in l]
            d_owner=[l for l in rows if "H3288_SPARSE_ISOLATION_OWNER_START" in l]
            d_owner_stop=[l for l in rows if "H3288_SPARSE_ISOLATION_OWNER_STOP" in l]
            dstop=[l for l in rows if "H3288_SPARSE_ISOLATION_STOP" in l]
            def kv_match(line,expected):
                fields=dict(re.findall(r"(\w+)=([^\s]+)",line))
                return all(fields.get(k)==v for k,v in expected.items())
            if SCHED=="small-strict":
                ce=not any("enabled=1" in l for l in cstart) and not cctrl_other
                de=bool(dstart) and all(kv_match(l,{"carrier":carrier,"role":role,"enabled":"1","witness":"1"}) for l in dstart)
                de=de and (bool(d_owner and d_owner_stop and dstop) and all(kv_match(l,{"enabled":"1","carrier":carrier,"role":role}) for l in d_owner) and all(kv_match(l,{"carrier":carrier,"role":role}) for l in d_owner_stop) and all(kv_match(l,{"reason":"stop"}) or kv_match(l,{"reason":"handoff"}) for l in d_owner_stop) and all(kv_match(l,{"consistent":"true","invariant_errors":"0","pending":"0","ordinary_pending":"0"}) for l in dstop))
                ce=ce and not any("H3288_BULK_CONTROL_" in l for l in rows)
                ce=ce and not cctrl_other
                ce=ce and not any("H3288_BULK_PRESSURE_WITNESS_MISSING" in l for l in rows)
            else:
                ce=not(cstart or cstop or cctrl_other)
                de=not(dstart or d_owner or d_owner_stop or dstop)
            l4_stop=[l for l in text.splitlines() if "WBD_M0_ARCH_L4_STOP" in l]
            actual_backend=next((re.search(r"backend=(\w+)",l).group(1) for l in applied if expect in l and re.search(r"backend=(\w+)",l)),None)
            xdp_open=[l for l in text.splitlines() if "WBD_M0_ARCH_L4 active=1 tx_only=1" in l]
            ring_open=[l for l in text.splitlines() if "WBD_M0_L4_RING_OPEN" in l]
            socket_proof=r.get("owned_socket_proof",{}).get(role,{})
            rx_afpacket=socket_proof.get("af_packet",False) and "scope=OWNED_PACKET_RX_SOCKET_L3" in text
            carrier_receipt=bool(actual_backend==r["requested_backend"] and rx_afpacket and ((bool(l4_stop and xdp_open and ring_open) and all((m:=re.search(r"published=(\d+) completed=(\d+).*?pending=(\d+)",l)) and m[1]==m[2] and m[3]=="0" for l in l4_stop)) if variant=="0" else (socket_proof.get("raw_ipproto255",False) and not xdp_open and not ring_open and not l4_stop)))
            r.setdefault("h3317_backend",{})[role]={"actual":actual_backend,"driver":"AF_XDP TX" if actual_backend=="l4" else "IPPROTO_RAW TX","rx":"AF_PACKET SOCK_DGRAM" if rx_afpacket else "unknown","xdp_open":xdp_open,"ring_open":ring_open,"l4_stop":l4_stop,"socket_proof":socket_proof,"qualified":carrier_receipt}
            shared_tun_stopped=any("V4_PUBLIC_SHARED_TUN_STOP" in l and "reader_joined=1" in l for l in rows)
            credit_stop=[l for l in rows if "WBD_M0_WORK_CREDIT_STOP" in l]
            if dstop:
                de=de and bool(credit_stop)
                # Check the real capacity; not all Game arms own an Elastic extra reserve.
                max_capacity={int(m.group(1)) for l in credit_stop if (m:=re.search(r"\bcapacity=(\d+)",l))}
                de=de and all((m:=re.search(r"\bcapacity=(\d+)",l)) and int(m[1]) in max_capacity for l in dstop)
            # Game group owns one logical owner; FEC_APPLIED carries protected lane count.
            fec_lines=[l for l in rows if "WBD_FEC_PRODUCT_PRESSURE mode=normal" in l]
            if mode.startswith("game"):
                lanes=mode[4]
                expected_game_fec="V4_PUBLIC_GAME_FEC_APPLIED role="+role+" lanes="+lanes+" mode="+("fixed profile="+str(GRADE) if mode.endswith("-fec") else "off profile=0")
                fec_exact=expected_game_fec in text
                if mode.endswith("-fec"):fec_exact=fec_exact and ("WBD_GAME_FEC_PIPELINE_START depth=2 lanes="+lanes in text and "WBD_FEC_PRODUCT_RX mode=game active_limit=896" in text)
                else:fec_exact=fec_exact and "WBD_GAME_FEC_PIPELINE_START" not in text
            elif mode=="fixed":
                fec_exact=any(kv_match(l,{"profile":str(GRADE),"policy":"FillFairGraded"}) for l in fec_lines)
            elif mode=="auto":
                fec_exact=("mode=auto" in text or "fec-auto" in text) and any("FEC" in l and ("mode=auto" in l or "profile=" in l or "profile_idx=" in l or "profile_index=" in l) for l in rows)
            else:
                fec_exact=not fec_lines and ("mode=off" in text or "mode=normal" in text or "mode=fec-off" in text)
            counters={}
            for key,ls in (("a",astop),("b",bstop),("c",cstop),("c_controller",cctrl_stop),("d",dstop)):
                counters[key]={}
                for l in ls:
                    for k,v in re.findall(r"\b(\w+)=(\d+)(?:\s|$)",l):
                        counters[key][k]=counters[key].get(k,0)+int(v)
            r["qos_witness"][role]={"applied":applied,"qos_exact":any(expect in l for l in applied),"a_state_exact":ae,"b_state_exact":be,"c_state_exact":ce,"d_state_exact":de,"fec_exact":fec_exact,"carrier_receipt":carrier_receipt,"actual_backend":actual_backend,"shared_tun_stopped":shared_tun_stopped,"mechanism_counters":counters,
                "a_rows":[l for l in rows if "H3288" in l and ("READY_QOS" in l or "STRICT_READY" in l or "QOS_READY" in l)],
                "b_rows":[l for l in rows if "H3288_STRICT_INGRESS_" in l],
                "c_rows":[l for l in rows if "H3288_BULK_PRESSURE_" in l or "H3288_BULK_CONTROL_" in l],"d_rows":[l for l in rows if "H3288_SPARSE_ISOLATION_" in l],
                "no_probes":"WBD_M0_TCP_INFO " not in text and "WBD_M0_TCP_PROBE_COST" not in text,
                "owner_start":len(re.findall(r"WBD_DUAL_RUST_TCP_OWNER_START generation=",text)),
                "owner_stop":len(re.findall(r"WBD_DUAL_RUST_TCP_OWNER_STOP generation=",text))}
        # Actual owned AF_PACKET socket receipts at retirement or final Stop.
        # This is not business packet loss; per-lane totals remain physical.
        r["game_rx_witness"]={}
        for role in (("client","server") if mode.startswith("game") else ()):
            text=log(role)
            expected=1
            socket_rows=[dict(zip(("generation","lane","incarnation","reason","packets","drops"),(int(g),int(l),int(i),reason,int(p),int(d)))) for g,l,i,reason,p,d in re.findall(
                r"H3289_GAME_RAW_RX_PACKET_STATS generation=(\d+) role="+role+r" lane=(\d+) incarnation=(\d+) reason=(retire|stop) packets=(\d+) drops=(\d+)",text)]
            keys=("generation","lane","enabled","slots","calls","observed","data","acks","rejected","truncated","skipped_acks","empty","peak","terminal_unprocessed","cpu_ns","wall_ns")
            batches=[dict(zip(keys,map(int,m))) for m in re.findall(
                r"H3289_GAME_RX_BATCH_STOP generation=(\d+) role="+role+r" lane=(\d+) enabled=(\d+) slots=(\d+) calls=(\d+) observed=(\d+) data=(\d+) acks=(\d+) rejected=(\d+) truncated=(\d+) skipped_acks=(\d+) empty=(\d+) peak=(\d+) terminal_unprocessed=(\d+) cpu_ns=(\d+) wall_ns=(\d+)",text)]
            sockets_ok=bool(socket_rows) and {x["lane"] for x in socket_rows if x["reason"]=="stop"}==set(range(1,int(mode[4])+1)) and all(x["drops"]<=x["packets"] for x in socket_rows) and len({(x["generation"],x["lane"],x["incarnation"]) for x in socket_rows})==len(socket_rows) and not re.search(r"H3289_GAME_RAW_RX_PACKET_STATS [^\r\n]*unavailable=",text)
            batches_ok=len(batches)==int(mode[4]) and {x["lane"] for x in batches}==set(range(1,int(mode[4])+1)) and all(x["enabled"]==expected and x["slots"]==expected*8 and x["cpu_ns"]>0 and x["wall_ns"]>0 and x["terminal_unprocessed"]<=8 for x in batches)
            if expected:
                batches_ok=batches_ok and all(x["calls"]>0 and (0<=x["peak"]<=8) and 0<=x["observed"]-sum(x[k] for k in ("data","acks","rejected","truncated","skipped_acks"))<=x["terminal_unprocessed"] for x in batches)
            else:
                batches_ok=batches_ok and all(not any(x[k] for k in ("calls","observed","data","acks","rejected","truncated","skipped_acks","empty","peak","terminal_unprocessed")) for x in batches)
            r["game_rx_witness"][role]={"expected":expected,"sockets":socket_rows,"batch":batches,"sockets_ok":bool(sockets_ok),"batch_ok":bool(batches_ok),"socket_packets":sum(x["packets"] for x in socket_rows),"socket_drops":sum(x["drops"] for x in socket_rows),"rx_cpu_ns":sum(x["cpu_ns"] for x in batches),"batch_data":sum(x["data"] for x in batches),"batch_observed":sum(x["observed"] for x in batches)}
        r["rx_witness_qualified"]=all(v["sockets_ok"] and v["batch_ok"] for v in r["game_rx_witness"].values())
        r["fec_runtime_evidence"]={role:[l for l in log(role).splitlines() if re.search(r"(FEC.*(?:PROFILE|profile|PRESSURE|STOP|ACTIVE|active|COPIED|copied|READBACK|COUNTERS)|(?:AUTO|QUALITY).*(?:profile|PROFILE|active|ACTIVE|fec|FEC)|V4_PUBLIC_GAME_FEC_APPLIED)",l)] for role in ("server","client")}
        # Audit-only: preserve selected product retransmission defaults; don't force experimental selectors.
        def kv(line):
            return {k:int(v) if v.isdecimal() else v for k,v in re.findall(r"(\w+)=([^\s]+)",line)}
        r["h3317_fec"]={}
        for role in ("server","client"):
            lines=log(role).splitlines()
            if mode.startswith("game"):
                reports=[kv(l) for l in lines if "H3317_GAME_FEC_ROWS_STOP " in l]
                classes=[kv(l) for l in lines if "H3317_GAME_FEC_CLASS_STOP " in l]
                for item,line in zip(classes,[l for l in lines if "H3317_GAME_FEC_CLASS_STOP " in l]):
                    hist=re.search(r"k_hist=\[([^]]*)\]",line)
                    item["k_hist"]=list(map(int,re.findall(r"\d+",hist[1]))) if hist else []
                valid=bool(reports) and bool(classes) and all(0<=x["sent"]==x["copied"]<=x["offered"]<=x["generated"]<=x["planned"] for x in reports)
                valid=valid and sum(x["r_planned"] for x in classes)==sum(x["planned"] for x in reports) and sum(x["r_sent"] for x in classes)==sum(x["sent"] for x in reports)
            else:
                reports=[kv(l) for l in lines if "WBD_H3066_FIXED_REPAIR_STOP " in l]
                classes=[kv(l) for l in lines if "H3344_NORMAL_FEC_CLASS_STOP " in l]
                for item,line in zip(classes,[l for l in lines if "H3344_NORMAL_FEC_CLASS_STOP " in l]):
                    hist=re.search(r"k_hist=\[([^]]*)\]",line)
                    item["k_hist"]=list(map(int,re.findall(r"\d+",hist[1]))) if hist else []
                helpers=[kv(l) for l in lines if "H3154_FEC " in l and "ready_blocks=" in l]
                raw_gen=sum(x["generated"] for x in reports);plan=sum(x["planned"] for x in reports);copied=sum(x["driver_copied"] for x in reports)
                collected=16*sum(x["ready_blocks"]+x["retired_returns"] for x in helpers)
                generated_lower=raw_gen+collected
                generated_upper=min(plan,generated_lower+16*len(helpers)) if helpers else generated_lower
                valid=bool(reports) and bool(classes) and 0<=generated_lower<=generated_upper<=plan and copied<=generated_upper and (not classes or (sum(x["r_planned"] for x in classes)==plan and all(len(x["k_hist"])==17 and sum(x["k_hist"])==x["closed"] and x["k_hist"][16]==x["full"] and x["full"]+x["partial"]==x["closed"] for x in classes)))
                if reports:r.setdefault("h3317_normal_generated",{})[role]={"helper":helpers,"sync_rows":raw_gen,"returned_math_rows":collected,"actual_math_rows_lower":generated_lower,"actual_math_rows_upper":generated_upper,"exact":not helpers,"meaning":"16-row helper may complete one uncollected job at Stop per owner; exact timely copied and plan unchanged."}
            rx=[l for l in lines if any(t in l for t in ("FEC_COUNTERS","FEC_PIPELINE_STOP","FEC_PRODUCT_RX","FEC_RECOVERY","FEC_RX_STOP","H3303_FEC_RX","H3303_RX_STAGE_STOP","H3154_FEC",'V4_PUBLIC_FEC2_READBACK'))]
            r["h3317_fec"][role]={"rows":reports,"classes":classes,"ledger_valid":valid,"normal_generated_bounds":r.get("h3317_normal_generated",{}).get(role),"receiver_evidence":rx,"retrans_receipts":[l for l in lines if any(t in l for t in ("H3299_DELAYED_RETRANS_","H3299_MIDDLE_TCP_STOP","H3302_PAIR_","H3307_PAIR_DOWN_"))]}
        if mode=="normal":
            for v in r["h3317_fec"].values():v["ledger_valid"]=not(v["rows"] or v["classes"])
        r["h3317_fec_valid"]=all(x["ledger_valid"] for x in r["h3317_fec"].values())
        for role in ("server","client"):
            cpu=r["cpu_window"].get(role,{})
            outer=cpu.get("wan_outer",{})
            total_bytes=sum(outer.get(k,0) for k in ("tx_bytes","rx_bytes"))
            total_packets=sum(outer.get(k,0) for k in ("tx_packets","rx_packets"))
            cpu["cpu_s_per_outer_GiB"]=cpu.get("cpu_s",0)*2**30/total_bytes if total_bytes else None
            cpu["cpu_s_per_Mpackets"]=cpu.get("cpu_s",0)*1e6/total_packets if total_packets else None
        r["load_progress"]={d:[sum(f["rx_bins"][i] for f in q.get("flows",[]) if f["direction"]==d) for i in range(LOAD_S)] for d in ("up","down")}
        integrity=bool(q) and len(q["flows"])==FLOWS and all(f["exact"] and f["bytes"]>0 and f["direction"]==DIRECTION for f in q["flows"])
        business=bool(q) and all(v["received"]>0 and v["accepted"]>0 for v in q["udp"].values()) and all(v in (0,1) if k=="ping-load" else v==0 for k,v in q["app_returncodes"].items()) and (r["cold_warmup_ping"].get("received") or 0)>0 and (r["post_idle_warmup_ping"].get("received") or 0)>0
        closure=len(r["stop"])==2 and all(v==0 for v in r["stop"].values()) and len(r["tun_removed"])==2 and all(r["tun_removed"].values()) and len(r["ns_cleanup"])==4 and all(r["ns_cleanup"].values())
        endpoints=all(x["qos_exact"] and x["a_state_exact"] and x["b_state_exact"] and x["c_state_exact"] and x["d_state_exact"] and x["fec_exact"] and x["carrier_receipt"] and x["shared_tun_stopped"] and x["no_probes"] and x["owner_start"]==x["owner_stop"] and x["owner_start"]>=1 for x in r["qos_witness"].values())
        r["h3317_actual_business_valid"]=bool(integrity and business and closure and r["h3317_fec_valid"] and all(x["fec_exact"] and x["carrier_receipt"] for x in r["qos_witness"].values()) and not r["errors"])
        r["dual_independent_qualified"]=masks["dual_independent_qualified"]
        r["business_qualification"]=bool(integrity and business and closure and endpoints and r["sample_qualification"] and r["client_affinity_qualified"] and r["server_affinity_qualified"] and r["rx_witness_qualified"] and r["physical_sample_qualified"] and r["h3317_fec_valid"] and not r["errors"] and r.get("phase")=="complete")
        r["mechanism_qualified"]={role:{"d":("PRESSURE_OBSERVED" if w["mechanism_counters"]["d"].get("activations",0)>0 else "NOT_CONTENDED_OR_DISABLED")} for role,w in r["qos_witness"].items()}
        r["load_qualification"]={label:{"offer_qualified":u["offer_qualified"],"receiver_socket_drops":u["receiver_socket_drops"],"minimum_midwindow_offer_pct":(100*min(u["tx_by_s"][5:LOAD_S-5])/u["pps"] if u["kind"]=="bulk" else None)} for label,u in q.get("udp",{}).items()}
        r["fixed_offer_qualification"]={"mode":RATE_MODE,"flows":[]}
        if RATE_MODE=="fixed":
            for flow in q.get("flows",[]):
                target=flow["target_bps"]*LOAD_S//8
                expected_sec=flow["target_bps"]/8
                bins=flow["tx_bins"][5:LOAD_S-5]
                mid_ok=sum(.93*expected_sec<=b<=1.07*expected_sec for b in bins)
                window=flow["tx_window_bytes"]
                r["fixed_offer_qualification"]["flows"].append({"flow":flow["flow"],"target_bytes":target,"actual_formal":window,"within_2pct":.98*target<=window<=1.02*target,"steady_bins_within_7pct":mid_ok,"steady_bins":len(bins),"pace_missed_ticks":flow["pace_missed_ticks"],"max_sendall_ms":flow["max_sendall_ms"],"tx_mbps":window*8/LOAD_S/1e6})
            r["fixed_offer_qualification"]["formed"]=len(r["fixed_offer_qualification"]["flows"])==FLOWS and all(x["within_2pct"] and x["steady_bins_within_7pct"]>=.95*x["steady_bins"] for x in r["fixed_offer_qualification"]["flows"])
        # A delivered business workload can be valid even if a fixed OFFER failed to form;
        # keep that quality separate and disallow a paired equal-load efficiency assertion.
        r["h3319_local_witness"]={role:[l for l in rows if "H3319_FEC_ROW_PLANNER_START " in l] for role,rows in r["native_receipts"].items()}
        local_expected=switches["WBD_H3319_FEC_ROW_PLANNER"]
        r["h3319_local_switch_exact"]=all(rows and all(re.search(r"\benabled="+local_expected+r"\b",l) for l in rows) for rows in r["h3319_local_witness"].values())
        r["h3319_peer_witness"]={role:[l for l in rows if "H3319_PEER_PRESSURE_STOP " in l] for role,rows in r["native_receipts"].items()}
        peer_expected=mode.startswith("game") and switches["WBD_H3319_PEER_PRESSURE"]=="1"
        r["h3319_peer_switch_exact"]=all((bool(rows) and all(re.search(r"\bscoped=1\b",l) for l in rows)) if peer_expected else not rows for rows in r["h3319_peer_witness"].values())
        debt_witness={role:[l for l in rows if "H3319_GAME_SOURCE_DEBT_START " in l] for role,rows in r["native_receipts"].items()}
        debt_expected=switches.get("WBD_H3319_GAME_SOURCE_DEBT")
        r["h3319_debt_witness"]=debt_witness
        r["h3319_debt_switch_exact"]=all((bool(rows) and all(re.search(r"\benabled="+debt_expected+r"\b",l) for l in rows)) if debt_expected is not None and mode.startswith("game") else not rows for rows in debt_witness.values())
        adapt_witness={role:[l for l in rows if "H3319_GAME_REPAIR_ADAPT_START " in l] for role,rows in r["native_receipts"].items()}
        adapt_expected=switches.get("WBD_H3319_GAME_REPAIR_ADAPT")
        r["h3319_adapt_witness"]=adapt_witness
        r["h3319_adapt_switch_exact"]=all((bool(rows) and all(re.search(r"\benabled="+adapt_expected+r"\b",l) for l in rows)) if adapt_expected is not None and mode.startswith("game") else not rows for rows in adapt_witness.values())
        edges=r.get("h3320_link",{})
        if "pressure" in edges and "recovery" in edges:
            before,after=edges["pressure"],edges["recovery"]
            deltas={}
            for dev,x in before["devices"].items():
                y=after["devices"][dev]
                deltas[dev]={"stats":{d:{k:int(z)-int(x["stats"][d].get(k,0)) for k,z in y["stats"][d].items() if isinstance(z,int)} for d in ("rx","tx")},"qdisc":[{"kind":row["kind"],"handle":row.get("handle"),**{k:row.get(k,0)-old.get(k,0) for k in ("drops","overlimits","requeues","packets","bytes")}} for row,old in zip(y["qdisc"],x["qdisc"])],"clean":all(q["kind"]=="noqueue" for q in x["qdisc"]+y["qdisc"]) and not x["filter"] and not y["filter"],"outer_filters_before_after":[x.get("outer_filter",[]),y.get("outer_filter",[])]}
            def softnet_rows(v):return [list(map(lambda n:int(n,16),l.split()[:3])) for l in v.splitlines() if l.strip()]
            soft=[dict(processed=y[0]-x[0],dropped=y[1]-x[1],time_squeeze=y[2]-x[2]) for x,y in zip(softnet_rows(before["softnet"]),softnet_rows(after["softnet"]))]
            edge_pairs=[("c/wan0","r/rc0"),("s/wan0","r/rs0")]
            gaps={a+"->"+b:deltas[a]["stats"]["tx"].get("packets",0)-deltas[b]["stats"]["rx"].get("packets",0) for a,b in edge_pairs+[(b,a) for a,b in edge_pairs]}
            socket_drops={k:v["socket_drops"] for k,v in r["game_rx_witness"].items()}
            if not mode.startswith("game"):
                normal_rows={role:[{"packets":int(p),"drops":int(d)} for p,d in re.findall(r"WBD_M0_RAW_RX_PACKET_STATS packets=(\d+) drops=(\d+)",log(role))] for role in ("client","server")}
                r["h3329_normal_socket_rows"]=normal_rows
                socket_drops={role:sum(row["drops"] for row in rows) for role,rows in normal_rows.items() if rows and not re.search(r"WBD_M0_RAW_RX_PACKET_STATS unavailable=",log(role))}
            link_clean=all(v["clean"] and all(d.get("dropped",0)==0 and d.get("errors",0)==0 and d.get("missed_errors",0)==0 and d.get("fifo_errors",0)==0 for d in v["stats"].values()) and all(q["drops"]==0 for q in v["qdisc"]) for v in deltas.values())
            intended_netem_drops={dev:sum(q["drops"] for q in v["qdisc"] if q["kind"]=="netem") for dev,v in deltas.items() if dev.startswith("r/")}
            endpoint_scoped_loss_free=all(all(d.get("dropped",0)==0 and d.get("errors",0)==0 and d.get("missed_errors",0)==0 and d.get("fifo_errors",0)==0 for d in v["stats"].values()) and all(q["drops"]==0 for q in v["qdisc"]) for dev,v in deltas.items() if not dev.startswith("r/"))
            r["h3320_link_summary"]=dict(devices=deltas,expected_netem_drops=intended_netem_drops,endpoint_scoped_loss_free=endpoint_scoped_loss_free,host_softnet_delta=soft,packet_gaps_sequential=gaps,start_span_ns=before["end_ns"]-before["begin_ns"],end_span_ns=after["end_ns"]-after["begin_ns"],socket_drops=socket_drops,zero_observed_scoped_loss=bool(link_clean and set(socket_drops)=={"client","server"} and not any(socket_drops.values())),meaning="Scoped interface/qdisc formal-edge deltas and owned AF_PACKET whole-session receipts; sequential edge snapshots produce packet gaps; host-global softnet not tunnel attribution.")
        sender="client" if DIRECTION=="up" else "server"
        receiver="server" if sender=="client" else "client"
        r["h3340_outer_repair"]={role:[kv(l) for l in log(role).splitlines() if "V4_PUBLIC_M2_OUTER " in l] for role in ("client","server")}
        r["h3340_outer_repair_off_exact"]=all(bool(rows) and all(z.get("role")==role and z.get("repair_enabled")==0 and z.get("original_frozen_retransmitted")==0 and z.get("repair_accepted_wire_bytes")==0 and z.get("repair_uncertain_wire_bytes")==0 for z in rows) for role,rows in r["h3340_outer_repair"].items())
        r["h3340_fec_m4"]={role:[kv(l) for l in log(role).splitlines() if "WBD_FEC_MAX_PIPELINE_STOP " in l] for role in ("client","server")}
        r["h3340_fec_m4_exact"]=all(bool(rows) and sum(z.get("source_copied",0) for z in rows)>0 and sum(z.get("repair_copied",0) for z in rows)>0 and sum(z.get("repair_copied",0) for z in rows)==sum(z["driver_copied"] for z in r["h3317_fec"][role]["rows"]) for role,rows in r["h3340_fec_m4"].items())
        selected=int(mode=="fixed" and GRADE in (4,5,6))
        r["h3341_short_repair"]={role:{"start":[kv(l) for l in log(role).splitlines() if "H3341_SHORT_REPAIR_START " in l],"stop":[kv(l) for l in log(role).splitlines() if "H3341_SHORT_REPAIR_STOP " in l]} for role in ("client","server")}
        fields=("planned","cached","copied","expired","not_sent","uncertain","pending","groups1","groups2","groups3","groups4plus")
        def short_exact(x):
            if not x["start"] or len(x["start"])!=len(x["stop"]):return False
            return all(z.get("enabled")==selected and z.get("profile")==GRADE for z in x["start"]) and all(all(isinstance(z.get(k),int) and z[k]>=0 for k in fields) and z["pending"]==0 and z["planned"]==z["copied"]+z["expired"]+z["not_sent"]+z["uncertain"] and z["cached"]<=z["planned"] and (selected or all(z[k]==0 for k in fields)) for z in x["stop"])
        r["h3341_short_repair_exact"]=all(short_exact(z) for z in r["h3341_short_repair"].values())
        r["h3347_base_quality"]={}
        for role in ("client","server"):
            rows=r["h3317_fec"][role]["rows"];classes=r["h3317_fec"][role]["classes"]
            configured=sum(base_repair_rows(k)*n for c in classes for k,n in enumerate(c["k_hist"]))
            planned=sum(x["planned"] for x in rows)
            generated=sum(x["generated"] for x in rows)
            copied=sum(x["driver_copied"] for x in rows)
            bounds=r["h3317_fec"][role]["normal_generated_bounds"] or {}
            r["h3347_base_quality"][role]={"grade":GRADE,"configured":configured,"planned":planned,"sync_generated":generated,"math_generated_lower":bounds.get("actual_math_rows_lower"),"math_generated_upper":bounds.get("actual_math_rows_upper"),"first_m4":copied,"configured_first_m4_pct":100*copied/configured if configured else None}
        r["qualification"]=r["h3341_short_repair_exact"] and r["h3340_fec_m4_exact"] and r["h3340_outer_repair_off_exact"] and r["business_qualification"] and r["cpu_quota"]["membership_exact"] and r["h3319_local_switch_exact"] and r["h3319_peer_switch_exact"] and r["h3319_debt_switch_exact"] and r["h3319_adapt_switch_exact"]
        r["h3345_requested_pps"]=int(os.environ["H3345_PPS"])
        game=(r.get("cycles") or [{}])[0].get("udp",{}).get("game-echo",{})
        formal=game.get("phases",{}).get("pressure",{})
        pps=r["h3345_requested_pps"];target=LOAD_S*pps
        r["h3345_offer_qualified"]=pps in (50,300,800,1000,1200,1600,1800,2200) and game.get("pps")==pps and formal.get("planned")==target and isinstance(formal.get("accepted"),int) and (formal["accepted"]==target and formal.get("generator_missed")==0 if pps==50 else .995*target<=formal["accepted"]<=target)
        edge=r.get("h3320_link_summary",{})
        r["h3345_link_exact"]=edge.get("endpoint_scoped_loss_free",False) and set(edge.get("socket_drops",{}))=={"client","server"} and not any(edge["socket_drops"].values()) and not any(z.get("dropped",0) for z in edge.get("host_softnet_delta",[])) and game.get("receiver_socket_drops")==0 and game.get("sender_socket_drops")==0
        shape={}
        for role in ("client","server"):
            classes=r["h3317_fec"][role]["classes"]
            threshold,mult,cap=short_shape(mode)
            predicted=sum(max(0,min(mult*k,cap)-base_repair_rows(k))*n for c in classes for k,n in enumerate(c["k_hist"]) if 1<=k<=threshold)
            actual_records=r["h3341_short_repair"][role]["stop"]
            actual=actual_records[0].get("planned") if len(actual_records)==1 else None
            shape[role]={"grade":GRADE,"expected_extra_rows_for_closed_groups":predicted if selected else 0,"actual_extra_rows_planned":actual,"threshold":threshold,"multiplier":mult,"cap":cap,"note":"Derived from closed k_hist; canceled/open/groups not offered may differ"}
            shape[role]["actual_not_over_theoretical"]=isinstance(actual,int) and 0<=actual<=shape[role]["expected_extra_rows_for_closed_groups"]
        r["h3345_shape"]=shape
        r["h3351_default_selected"]=r["h3351_default_gates_absent"] and r["h3341_short_repair_exact"]
        r["h3351_expected_short_enabled"]=selected
        r["h3354_quality"]=quality_snapshot(log("client"),GE_DIR)
        r["h3355_rotation"]=rotation_quality(log("client"),GE_DIR)
        r["h3354_qdisc"]=direction_qdisc({d:next((q for q in edge.get("devices",{}).get(dev,{}).get("qdisc",[]) if q["kind"]=="netem"),{}) for d,dev in (("up","r/rs0"),("down","r/rc0"))},GE_DIR)
        # Actual application, carrier, CPU and link proof are separate from whether
        # the NEW report is numerically usable. No product probe or synthetic stats.
        r["h3354_actual_scope"]=r["business_qualification"] and r["cpu_quota"]["membership_exact"] and r["h3345_offer_qualified"] and r["h3345_link_exact"] and r["h3351_default_gates_absent"] and r["h3354_qdisc"]["qualified"] and r["h3340_outer_repair_off_exact"]
        r["qualification"]=r["h3354_actual_scope"] and r["h3355_rotation"]["qualifies"]
        save(out/"receipt.json",r)
        print("H3288_RESULT",json.dumps({k:r.get(k) for k in ("mode","condition","direction","variant","qualification","errors","load_sample_count","business_qualification","load_qualification","load_progress","game_rx_witness")}),flush=True)
    return 0 if r["qualification"] else 1

if __name__=="__main__":
    if sys.argv[1]=="tcp":tcp_app(sys.argv[2],sys.argv[3],sys.argv[4],sys.argv[5])
    elif sys.argv[1]=="udp":udp_flow(sys.argv[2],sys.argv[3],sys.argv[4],int(sys.argv[5]),sys.argv[6],sys.argv[7],sys.argv[8],sys.argv[9],int(sys.argv[10]),int(sys.argv[11]),int(sys.argv[12]))
    elif sys.argv[1]=="short":short_app(sys.argv[2],sys.argv[3],sys.argv[4],int(sys.argv[5]))
    else:
        import platform
        assert os.geteuid()==0 and os.environ.get("GITHUB_ACTIONS")=="true"
        assert sys.argv[1]=="pair" and len(sys.argv)==8,sys.argv[:2]
        root,out,source,mode,order=P(sys.argv[2]).resolve(),P(sys.argv[3]).resolve(),sys.argv[4],sys.argv[5],sys.argv[6].split(",")
        expected_ref=sys.argv[7]
        assert os.environ.get("GITHUB_REF")==expected_ref and expected_ref.startswith("refs/heads/experiment/")
        assert re.fullmatch(r"[0-9a-f]{40}",source)
        assert PAIR=="audit"
        assert order==["B-base"]
        assert all(re.fullmatch(r"(?:A|B)-(?:base|client|server|both)",a) for a in order)
        quota_role=os.environ.get("H3319_CPU_ROLE","none")
        assert quota_role in ("none","client","server","both")
        assert order[0]=="A-base" if quota_role!="none" else all(a.endswith("-base") for a in order)
        flag_names=(os.environ["H3319_LOCAL_FLAG"],os.environ["H3319_PEER_FLAG"])
        assert len(set(flag_names))==2 and all(re.fullmatch(r"WBD_[A-Z0-9_]+",n) for n in flag_names)
        switch_values={"A":("1","0"),"B":("1","0")}
        debt_flag=os.environ.get("H3319_GAME_DEBT_FLAG")
        assert not debt_flag or debt_flag=="WBD_H3319_GAME_SOURCE_DEBT"
        adapt_flag=os.environ.get("H3319_GAME_ADAPT_FLAG")
        assert not adapt_flag or adapt_flag=="WBD_H3319_GAME_REPAIR_ADAPT"
        variant=os.environ.get("H3318_BACKEND","0")
        assert variant in ("0","1")
        assert mode in ("normal","fixed","auto") and GE==20 and DIRECTION in ("up","down") and SCHED=="flow-fair" and not PRESSURE and FLOWS==0 and int(os.environ["H3345_PPS"])==50 and LOAD_S==120
        assert D_FLAG=="WBD_H3288_SPARSE_ISOLATION"
        m=json.loads((root/"manifest.json").read_text())
        assert m["source_sha"]==source and m["architecture"]==platform.machine() and m["production_release"] is True and m["test_probe_exports"] is False
        assert set(m["rust_features"])=={"m0_v4_embedded_go","fec2_product_record","native_fec_acceleration"}
        for n,h in m["sha256"].items():
            assert hashlib.sha256((root/n).read_bytes()).hexdigest()==h,n
        out.mkdir(parents=True,exist_ok=True)
        results=[];all_arms=[];derived={}
        for i,arm in enumerate(order):
            choice,cap=arm.split("-")
            assert cap=="base" or (cap==quota_role and bool(derived))
            caps={role:derived[role] if role in derived and cap in (role,"both") else None for role in ("client","server")}
            switches=dict(zip(flag_names,switch_values[choice]))
            if debt_flag:switches[debt_flag]="1"
            if adapt_flag:switches[adapt_flag]="1"
            # Actual cold defaults, no policy selectors.
            if choice=="A":switches["WBD_H3341_SHORT_REPAIR"]="0"
            assert (DEFAULT_GATES & set(switches))==({"WBD_H3341_SHORT_REPAIR"} if choice=="A" else set())
            path=out/f"{i:02}-{arm}";rc=runner(root,path,source,source,mode,"ge",variant,arm,caps,switches)
            receipt=json.loads((path/"receipt.json").read_text())
            results.append({"arm":arm,"rc":rc,"receipt":str(path/"receipt.json")})
            all_arms.append(receipt)
            if arm=="A-base" and quota_role!="none":
                if not receipt.get("qualification"):break
                sender="client" if DIRECTION=="up" else "server"
                ratios={sender:float(os.environ["H3320_SENDER_RATIO"]),("server" if sender=="client" else "client"):float(os.environ["H3320_RECEIVER_RATIO"])}
                derived={role:max(.25,round(receipt["cpu_window"][role]["cores"]*ratios[role],3)) for role in ("client","server")}
                fixed=os.environ.get("H3338_FIXED_SENDER_CORES","")
                if fixed:derived[sender]=float(fixed)
            if not receipt.get("ns_cleanup") or not all(receipt["ns_cleanup"].values()) or "FORCED" in receipt.get("stop",{}).values():break
        offered={x["cpu_arm"]:x["cycles"][0]["udp"]["game-echo"]["phases"]["pressure"]["accepted"] for x in all_arms if x.get("cycles") and x["cycles"][0].get("udp",{}).get("game-echo")}
        pair_offer_exact=len(offered)==1 and offered.get("B-base")==LOAD_S*50
        affinity_exact=len(all_arms)==len(order) and all(x.get("cpu_masks")==all_arms[0].get("cpu_masks") for x in all_arms)
        save(out/"cpu-summary.json",{"order":order,"derived_cap_cores":derived,"source":source,"mode":mode,"direction":DIRECTION,"variant":variant,"results":results,"affinity_exact":affinity_exact,"no_retry":True,"formal_accepted_datagrams_by_arm":offered,"pair_offer_exact":pair_offer_exact,"single_smoke":False})
        raise SystemExit(0 if len(results)==len(order) and all(x["rc"]==0 for x in results) and affinity_exact and pair_offer_exact else 1)
