#!/usr/bin/env python3
"""H3305 exact single-direction RAW credit same-host qualification; L4 reference separate."""
import concurrent.futures as cf, base64, hashlib, json, os, pathlib, re, secrets, select, socket, struct, zlib, subprocess as sp, sys, tempfile, threading, time, traceback, statistics as stat
P=pathlib.Path
SELF=P(__file__).resolve()
HOST="10.90.0.2"
PORT=18480
UDP=18491
PRESSURE=os.environ.get('H3288_PRESSURE','1')=='1'
FLOWS=int(os.environ.get('H3288_FLOWS','4')) if PRESSURE else 0
SCHED=os.environ.get('H3288_SCHEDULER','small-strict')
PRE_S=15
LOAD_S=int(os.environ.get('H3288_LOAD_S','120'))
POST_S=10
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
RETRANS_FLAG='WBD_H3299_DELAYED_MIDDLE_RETRANS'
RATE_MODE="unlimited"
TCP_FIXED_UP_BPS=60_000_000
TCP_FIXED_DOWN_BPS=95_000_000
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
        phases[label]=dict(planned=duration*pps,accepted=len(ids),received=len(received),echoed=len(echoes),missing=miss,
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

PAIR=os.environ.get('H3302_PAIR','raw-credit')
RAW_FLAG='WBD_M0_QOS_FIXTURE_RAW'
CREDIT_FLAG='WBD_H3305_RAW_CREDIT'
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
        def qdisc(x):return next(row for row in x["qdisc"][dev] if row.get("root"))
        a,b=qdisc(first),qdisc(last)
        out["qdisc_delta"][dev]={k:b.get(k,0)-a.get(k,0) for k in ("bytes","packets","drops","overlimits","requeues")}
        out["qdisc_delta"][dev]["options"]=b.get("options",{})
        out["qdisc_delta"][dev]["peak_qlen"]=max(qdisc(x).get("qlen",0) for x in samples if dev in x.get("qdisc",{}))
    return out
def raw_engine_receipt(log,role,expected_raw,enabled):
    lines=[l for l in log.splitlines() if "H3305_RAW_ENGINE_STOP " in l]
    rows=[dict(re.findall(r"(\w+)=([^\s]+)",l)) for l in lines]
    # Explicit0/1 always exposes the cold engine Stop, even for L4.
    assert rows,("missing actual RAW engine Stop",role,expected_raw)
    assert expected_raw or not enabled
    keys=("generation","active_turns","limited_turns","zero_turns","blocked_native_inputs","waits","min_slots","actual_turns","submitted","copied","backpressure")
    for x in rows:
        assert x["role"]==role and x["enabled"] in (("true","1") if enabled else ("false","0")),x
        assert all(x[k].isdigit() for k in keys),x
        assert 0<=int(x["min_slots"])<=32 and int(x["copied"])<=int(x["submitted"]),x
        assert int(x["limited_turns"])<=int(x["active_turns"]) and int(x["backpressure"])<=int(x["actual_turns"]),x
        if not enabled:assert all(int(x[k])==0 for k in ("active_turns","limited_turns","zero_turns","blocked_native_inputs","waits")) and int(x["min_slots"])==32,x
    assert sum(int(x["actual_turns"]) for x in rows)>0 and sum(int(x["copied"]) for x in rows)>0,rows
    return rows

def raw_fd_receipt(log,role,enabled):
    rows=[dict(re.findall(r"(\w+)=([^\s]+)",l)) for l in log.splitlines() if "H3305_RAW_FD_STOP " in l]
    if not enabled:
        assert not rows,(role,"unexpected RAW FD hot counters for gate0/L4",rows)
        return rows
    assert rows and any(x["reason"]=="stop" for x in rows),(role,"missing gate1 RAW FD final Stop",rows)
    keys=("generation","fd","attempted","copied","partial","zero_eagain","limited","blocked","min_grant","readiness_checks","writable_reopens","grows","error_probes","end_limit")
    for x in rows:
        assert x["role"]==role and x["reason"] in ("stall_reopen","route_reopen","stop"),x
        assert all(x[k].isdigit() for k in keys),x
        assert int(x["copied"])<=int(x["attempted"]) and 0<=int(x["min_grant"])<=32 and 1<=int(x["end_limit"])<=32,x
        assert x["blocked_now"] in ("true","false","1","0"),x
    assert sum(int(x["copied"]) for x in rows)>0,rows
    return rows

def l4_witness(log):
    opens=[dict(re.findall(r"(\w+)=([^\s]+)",l)) for l in log.splitlines() if "WBD_M0_L4_RING_OPEN " in l]
    active=[dict(re.findall(r"(\w+)=([^\s]+)",l)) for l in log.splitlines() if "WBD_M0_ARCH_L4 " in l and "active=1" in l]
    assert opens and active,(opens,active)
    assert all(x["actual_zerocopy"] in ("0","1") and int(x["slots"])>0 and int(x["ifindex"])>0 for x in opens),opens
    assert all(x["active"]=="1" and x["tx_only"]=="1" and x["actual_zerocopy"] in ("0","1") for x in active),active
    return dict(opens=opens,active=active)

def runner(root,out,product,built,mode,condition,variant):
    out.mkdir(parents=True,exist_ok=True)
    assert mode=="fixed" and condition=="ge" and variant in ("0","1","2")
    assert SCHED == "flow-fair" and DIRECTION in ("up","down") and FLOWS==2 and PRESSURE
    r=dict(product_source=product,binary_source=built,mode=mode,condition=condition,ge=GE,variant=variant,direction=DIRECTION,scheduler=SCHED,pressure=PRESSURE,cycles=[],errors=[],stop={},stage_markers=[],samples_file="samples.jsonl",clock=clock_receipt(),expected_flags={role:{D_FLAG:"0",PACKET_STATS:"1",RX_FLAG:"1",RETRANS_FLAG:"0"} for role in ("client","server")})
    r["pair"]=PAIR
    r["rate_mode"]=RATE_MODE
    r["actual_single_direction_bulk"]=DIRECTION
    assert PAIR=="raw-credit"
    server_root=root
    if PAIR=="compat":
        server_root=P(os.environ["H3302_COMPAT_PEER_DIR"]).resolve()
        old_source=os.environ["H3302_COMPAT_PEER_SOURCE"]
        old=json.loads((server_root/"manifest.json").read_text())
        assert re.fullmatch(r"[0-9a-f]{40}",old_source) and old["source_sha"]==old_source and old["architecture"]=="aarch64" and old["production_release"] and old["test_probe_exports"] is False
        assert set(old["rust_features"])=={"m0_v4_embedded_go","fec2_product_record","native_fec_acceleration"}
        for name,digest in old["sha256"].items():assert hashlib.sha256((server_root/name).read_bytes()).hexdigest()==digest,name
        r["legacy_server_source"]=old_source
    r["endpoint_binary_source"]={"client":built,"server":r.get("legacy_server_source",built)}
    for role in ("client","server"):
        r["expected_flags"][role][RETRANS_FLAG]="0"
        r["expected_flags"][role][CREDIT_FLAG]="1" if variant=="1" and role=="client" else "0"
    if variant!="2":r["expected_flags"]["client"][RAW_FLAG]="1"
    r["reference_only"]=(variant=="2")
    
    procs={};created=[];links=[];secret=tempfile.TemporaryDirectory(prefix="h3283-private-");tmp=P(secret.name)
    tag=secrets.token_hex(3);names={k:"h3283-"+k+"-"+tag for k in "csro"}
    phase="setup";sampler_stop=threading.Event();sampler=None;lease=None;log_threads=[]
    env={k:v for k,v in os.environ.items() if not k.startswith(("WBD_","MALLOC_")) and k not in ("GODEBUG","GOGC","GOMEMLIMIT","LD_PRELOAD")};env["LD_LIBRARY_PATH"]=str(root)
    # Standard Go runtime GC observation only; no GOGC, GOMEMLIMIT, forced GC
    # or allocator trim. gctrace shows Go live bytes when an actual GC occurs.
    native_env={role:{**env,**r['expected_flags'][role]} for role in ('client','server')}
    native_env['server']['LD_LIBRARY_PATH']=str(server_root)
    masks=cpu_masks(variant);r["cpu_masks"]=masks
    cgline=next((l.split(":",2)[2] for l in read("/proc/self/cgroup").splitlines() if l.startswith("0::")),"/")
    cg=P("/sys/fs/cgroup")/cgline.lstrip("/")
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
    def mark(label,snapshot=False):
        nonlocal phase
        phase=label;r["stage_markers"].append(dict(phase=label,monotonic_ns=now(),epoch_ns=time.time_ns()))
        snap_q={dev:json.loads(call("r","tc","-s","-j","qdisc","show","dev",dev).stdout) for dev in ("rc0","rs0")} if "r" in created else {}
        r.setdefault("stage_qdisc",{})[label]=snap_q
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
        call("s",server_root/"wbd-v4-server","--init-route-key-file",tmp/"route.hex")
        common=["--server-name","h3283.example.test","--route-key-hex-file",tmp/"route.hex","--outer-mtu",1460,"--mode",{"normal":"normal","fixed":"fec-fixed","auto":"fec-auto","game2":"game2","game2-fec":"game2","game4":"game4","game4-fec":"game4"}[mode]]+(["--fec-profile","6"] if mode=="fixed" else ["--game-fec","fixed6" if mode.endswith("-fec") else "off"] if mode.startswith("game") else [])
        s=start("server","s",server_root/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.25.1.2","--local-port",443,"--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--lease-pool","10.66.0.128/25","--users-file",tmp/"users.json","--tls-cert",tmp/"cert.pem","--tls-key",tmp/"key.pem","--full-cone=false",*common,native=True)
        wait("server","V4_PUBLIC_GAME_MULTI_SERVER_READY role=server" if mode.startswith("game") else "V4_PUBLIC_MULTI_SERVER_READY role=server")
        sampler=threading.Thread(target=samples,daemon=True);sampler.start()
        mark("server-cold");time.sleep(1)
        c=start("client","c",root/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.25.2.2","--local-port",44100,"--peer-ip","10.25.1.2","--peer-port",443,"--tun-name","wbdc0","--username","memory","--password-file",tmp/"pw","--auto-ip","--installation-id-file",tmp/"install","--tls-ca-pem",tmp/"cert.pem","--tls-verify-server","--rotation-interval","0s",*common,"--client-priority","normal","--packet-scheduler",SCHED,native=True)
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
        r["native_env"]={role:{k:v for k,v in (item.split("=",1) for item in read(f"/proc/{p.pid}/environ").split("\0") if "=" in item) if k.startswith(("WBD_","MALLOC_")) or k in ("GODEBUG","GOGC","GOMEMLIMIT","LD_PRELOAD")} for role,p in (("server",s),("client",c))}
        assert r["native_env"]==r["expected_flags"],r["native_env"]
        r["native_affinity"]={k:sorted(os.sched_getaffinity(v.pid)) for k,v in (("server",s),("client",c))}
        assert all(r["native_affinity"][k]==masks["native"][k] for k in ("client","server")) and r["native_affinity"]["server"]!=r["native_affinity"]["client"],r["native_affinity"]
        r["tun_readback"]={n:json.loads(call(n,"ip","-j","link","show","dev",dev).stdout) for n,dev in (("s","wbds0"),("c","wbdc0"))}
        r["route_readback"]=call("s","ip","-4","-o","-N","route","show","exact",lease+"/32").stdout
        for dev in ("rc0","rs0"):
            call("r","tc","qdisc","replace","dev",dev,"root","netem","delay","200ms","loss","gemodel",("1.441176%" if GE==5 else "7.10714%"),"25%","90%","0.1%","limit",262144)
        r["unlimited_underlay"]={dev:json.loads(call("r","tc","-s","-j","qdisc","show","dev",dev).stdout) for dev in ("rc0","rs0")}
        for dev,rows in r["unlimited_underlay"].items():
            rootrow,=[q for q in rows if q.get("root")]
            assert rootrow["kind"]=="netem" and rootrow["options"]["limit"]==262144 and abs(rootrow["options"]["delay"]["delay"]-.2)<.001 and "loss-gemodel" in rootrow["options"] and not rootrow["options"].get("rate"),(dev,rows)
            assert not any(q["kind"] in ("tbf","htb","cake") for q in rows),rows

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
        specs=[("voice-up","voice","up",18510,50,128,1),("voice-down","voice","down",18511,50,128,1),("voice-up-large","voice","up",18513,50,1152,1),("voice-down-large","voice","down",18514,50,1152,1),
               ("direct-underlay","direct","up",18512,5,128,1)]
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
        gate=now()+2_000_000_000
        gtmp=gatefile.with_suffix(".tmp");gtmp.write_text(str(gate));gtmp.replace(gatefile)
        r["gate_ns"]=gate;r["pressure_gate_ns"]=gate+PRE_S*1_000_000_000
        pping=start("ping-load","c",sys.executable,"-u","-c","import os,sys,time; time.sleep(max(0,(int(sys.argv[1])-time.monotonic_ns())/1e9)); os.execvp('ping',['ping','-n','-i','0.5','-c',sys.argv[2],'-w',sys.argv[3],'10.66.0.1'])",gate,TOTAL_S*2,TOTAL_S+5)
        sleep_until(gate);mark("prelude")
        sleep_until(gate+PRE_S*1_000_000_000);mark("pressure")
        sleep_until(gate+(PRE_S+10)*1_000_000_000)
        r["loaded_short"]=short_window("loaded",lease)
        sleep_until(gate+(PRE_S+LOAD_S)*1_000_000_000);mark("recovery")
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
            app_returncodes={k:procs[k].returncode for k in app_keys},ping=ping_summary(log("ping-load")),
            tcp_tx_mbps_by_direction={d:sum(f["tx_window_bytes"] for f in flows if f["direction"]==d)*8/LOAD_S/1e6 for d in ("up","down")},tcp_mbps=sum(f["window_bytes"] for f in flows)*8/LOAD_S/1e6,tcp_mbps_by_direction={d:sum(f["window_bytes"] for f in flows if f["direction"]==d)*8/LOAD_S/1e6 for d in ("up","down")},all_bulk_active_seconds=sum(all(f["rx_bins"][i]>0 for f in flows) for i in range(LOAD_S)) if flows else None)]
        mark("post-drain");r["post_idle_warmup_ping"]=ping_now("post-load-ping")
        r["phase"]="complete"
    except Exception as e:
        r["errors"].append(repr(e));r["traceback"]=traceback.format_exc()
    finally:
        sampler_stop.set()
        if sampler:sampler.join(timeout=5)
        for k in list(procs):
            if k not in ("server","client") and procs[k].poll() is None:stop(k)
        for k in ("client","server"):
            if k in procs and k not in r["stop"]:r["stop"][k]=stop(k)
        r["tun_removed"]={n:call(n,"ip","link","show","dev",dev,check=False).returncode!=0 for n,dev in (("s","wbds0"),("c","wbdc0")) if n in created}
        r["ns_cleanup"]={n:call(None,"ip","netns","del",names[n],check=False).returncode==0 for n in reversed(created)}
        for l in links:call(None,"ip","link","del",l,check=False)
        for t in log_threads:t.join(timeout=3)
        secret.cleanup()

        markers=("H3305_","H3285_","WBD_FEC_MAX_PIPELINE","H3302_","H3299_","H3297_","H3296_","H3289_","H3288_","WBD_M0_ARCH_L4_STOP","V4_ORIGINAL_GO_CLIENT_NATIVE_READY","V4_PUBLIC_FEC2_READBACK","V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE","V4_PUBLIC_GAME_FEC_APPLIED","H3286_GAME_RAW_","M0_GAME_M4_","WBD_M0_GAME_","V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY","V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE","V4_PUBLIC_GAME_FEC_APPLIED","V4_ORIGINAL_GO_GAME_NATIVE_READY","V4_PUBLIC_GAME_MULTI_SERVER_READY","H3271_MIDDLE_ADMISSION","H3221_SPARSE_UDP_ADMISSION","H3188_ELASTIC_RESERVE","WORK_MAILBOX","WORK_CREDIT","WORK_SOURCE","WORK_QUEUE","WBD_CLIENT_QOS","WBD_DUAL_RUST_TCP_OWNER","V4_PUBLIC_SHARED_TUN_STOP","V4_PUBLIC_MULTI_NATIVE_STOP_DRAINED","FEC_PRODUCT","FEC_EFFECTIVE","FEC2_READBACK","FEC_RECOVERY","FIXED_REPAIR_STOP","M4_","RAW_STALL")
        r["native_receipts"]={role:[l for l in log(role).splitlines() if any(k in l for k in markers)] for role in ("server","client")}
        phase_samples=[json.loads(l) for l in read(out/"samples.jsonl").splitlines() if l]
        q=r["cycles"][0] if len(r["cycles"])==1 else {}
        gate=r.get("pressure_gate_ns",0)
        load=[x for x in phase_samples if gate<=x.get("monotonic_ns",0)<=gate+LOAD_S*1_000_000_000 and all(x.get("process",{}).get(role) for role in ("server","client"))]
        r["load_sample_count"]=len(load)
        r["physical_sample_qualified"]=bool(load) and len(load)>=2 and all(x["process"][role].get("wan0") for x in load for role in ("client","server"))
        r["sample_qualification"]=bool(gate) and len(load)>=max(5,LOAD_S*.8) and all(p["stat"]["starttime"]==r["starttimes"][role] for x in load for role,p in x["process"].items())
        r["cpu_window"]=cpu_summary(load,q)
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
            carrier_receipt=(bool(l4_stop) and all((m:=re.search(r"published=(\d+) completed=(\d+).*?pending=(\d+)",l)) and m[1]==m[2] and m[3]=="0" for l in l4_stop)) if actual_backend=="l4" else bool(actual_backend)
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
                expected_game_fec="V4_PUBLIC_GAME_FEC_APPLIED role="+role+" lanes="+lanes+" mode="+("fixed profile=6" if mode.endswith("-fec") else "off profile=0")
                fec_exact=expected_game_fec in text
                if mode.endswith("-fec"):fec_exact=fec_exact and ("WBD_GAME_FEC_PIPELINE_START depth=2 lanes="+lanes in text and "WBD_FEC_PRODUCT_RX mode=game active_limit=896" in text)
                else:fec_exact=fec_exact and "WBD_GAME_FEC_PIPELINE_START" not in text
            elif mode=="fixed":
                fec_exact=any("profile=6" in l and "policy=FillFairGraded" in l for l in fec_lines)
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
                batches_ok=batches_ok and sum(x["data"] for x in batches)>0 and all(x["calls"]>0 and (0<=x["peak"]<=8) and 0<=x["observed"]-sum(x[k] for k in ("data","acks","rejected","truncated","skipped_acks"))<=x["terminal_unprocessed"] for x in batches)
            else:
                batches_ok=batches_ok and all(not any(x[k] for k in ("calls","observed","data","acks","rejected","truncated","skipped_acks","empty","peak","terminal_unprocessed")) for x in batches)
            r["game_rx_witness"][role]={"expected":expected,"sockets":socket_rows,"batch":batches,"sockets_ok":bool(sockets_ok),"batch_ok":bool(batches_ok),"socket_packets":sum(x["packets"] for x in socket_rows),"socket_drops":sum(x["drops"] for x in socket_rows),"rx_cpu_ns":sum(x["cpu_ns"] for x in batches),"batch_data":sum(x["data"] for x in batches),"batch_observed":sum(x["observed"] for x in batches)}
        r["rx_witness_qualified"]=all(v["sockets_ok"] and v["batch_ok"] for v in r["game_rx_witness"].values())
        r["fec_runtime_evidence"]={role:[l for l in log(role).splitlines() if re.search(r"(FEC.*(?:PROFILE|profile|PRESSURE|STOP|ACTIVE|active|COPIED|copied|READBACK|COUNTERS)|(?:AUTO|QUALITY).*(?:profile|PROFILE|active|ACTIVE|fec|FEC)|V4_PUBLIC_GAME_FEC_APPLIED)",l)] for role in ("server","client")}
        r["retrans_witness"]={}
        def retx_fields(line):
            vals=dict(re.findall(r"(\w+)=([^\s]+)",line))
            return {k:int(v) if v.isdecimal() else v for k,v in vals.items()}
        def receipt_valid(x,expected_variant):
            required=("original_copied","original_copied_inner_bytes","retx_copied","retx_copied_inner_bytes","retained","retained_bytes","scheduled","scheduled_bytes","pending","pending_capacity_bytes","pending_inner_bytes","cap_blocked","cap_blocked_bytes","dispatched","dispatched_inner_bytes","receipts","receipt_inner_bytes","actual_copied","actual_copied_inner_bytes","not_copied","not_copied_inner_bytes","cleared","cleared_bytes","peak","peak_capacity_bytes","min_dispatch_delay_us","max_dispatch_delay_us","sum_dispatch_delay_us")
            if not all(isinstance(x.get(k),int) and x[k]>=0 for k in required):return False
            if not all(x.get(k)=="true" for k in ("retained_consistent","scheduled_consistent","receipt_consistent")):return False
            if x.get("enabled")!=str(expected_variant=="1").lower():return False
            n=x["dispatched"];lo=x["min_dispatch_delay_us"];hi=x["max_dispatch_delay_us"];total=x["sum_dispatch_delay_us"]
            if n:
                if not(20000<=lo<=hi and lo*n<=total<=hi*n):return False
            elif any((lo,hi,total)):return False
            if not (x.get("limit_packets")==512 and x.get("limit_capacity_bytes")==1048576 and x["peak"]<=512 and x["peak_capacity_bytes"]<=1048576 and x["pending"]<=x["peak"] and x["pending_capacity_bytes"]<=x["peak_capacity_bytes"]):return False
            if not(x["retained"]==x["scheduled"]+x["cap_blocked"] and x["retained_bytes"]==x["scheduled_bytes"]+x["cap_blocked_bytes"]):return False
            if not(x["scheduled"]==n+x["cleared"]+x["pending"] and x["scheduled_bytes"]==x["dispatched_inner_bytes"]+x["cleared_bytes"]+x["pending_inner_bytes"]):return False
            if not(x["receipts"]<=n and x["receipt_inner_bytes"]<=x["dispatched_inner_bytes"] and x["receipts"]==x["actual_copied"]+x["not_copied"] and x["receipt_inner_bytes"]==x["actual_copied_inner_bytes"]+x["not_copied_inner_bytes"]):return False
            if expected_variant=="0" and any(x[k] for k in required if k not in ("original_copied","original_copied_inner_bytes","retx_copied","retx_copied_inner_bytes")):return False
            return True
        for role in ("server","client"):
            rows=log(role).splitlines()
            starts=[retx_fields(l) for l in rows if "H3299_DELAYED_RETRANS_START " in l]
            stops=[retx_fields(l) for l in rows if "H3299_DELAYED_RETRANS_STOP " in l]
            logical=[retx_fields(l) for l in rows if "H3299_MIDDLE_TCP_STOP " in l]
            carrier=mode.split("-")[0] if mode.startswith("game") else "normal"
            scope=bool(starts and stops) and len(starts)==len(stops) and all(x.get("carrier")==carrier and x.get("role")==role and x.get("enabled")==int(r["expected_flags"][role][RETRANS_FLAG]) for x in starts)
            valid=scope and all(receipt_valid(x,r["expected_flags"][role][RETRANS_FLAG]) for x in stops)
            logical_keys=("bytes_sent","bytes_retrans","total_retrans","timeouts","recoveries","dsack_dups","undos","region_waves")
            logical_ok=bool(logical) and all(all(isinstance(x.get(k),int) for k in logical_keys) for x in logical)
            sums={k:sum(x[k] for x in logical) for k in logical_keys} if logical_ok else {}
            totals={k:sum(x.get(k,0) for x in stops) for k in ("original_copied","original_copied_inner_bytes","retx_copied","retx_copied_inner_bytes","scheduled","dispatched","dispatched_inner_bytes","receipts","actual_copied","actual_copied_inner_bytes","not_copied","cap_blocked","cleared","pending")}
            totals["extra_actual_ratio"]=totals["actual_copied_inner_bytes"]/totals["original_copied_inner_bytes"] if totals["original_copied_inner_bytes"] else None
            r["retrans_witness"][role]={"starts":starts,"stops":stops,"logical_connections":logical,"logical_sums":sums,"copied_sums":totals,"copy_receipt_qualified":valid,"logical_qualified":logical_ok,"actual_extra_copied":totals["actual_copied"]>0}
        r["h3302_pair_witness"]={}
        for role in ("client","server"):
            pair_rows=[l for l in log(role).splitlines() if "H3302_" in l]
            tx=[retx_fields(l) for l in pair_rows if "H3302_PAIR_TX_STOP " in l]
            rx=[retx_fields(l) for l in pair_rows if "H3302_PAIR_RX_STOP " in l]
            tx_keys=("marked","refused","exhausted","next_id")
            rx_keys=("decoded","invalid","admitted","suppressed","rejected","tracked","capacity_fail_open","expired","recommit","live","peak","limit","ttl_ms")
            def numeric(x,keys):return all(isinstance(x.get(k),int) and x[k]>=0 for k in keys)
            role_variant=r["expected_flags"][role][RETRANS_FLAG]
            tx_expected=role_variant=="1" and r["retrans_witness"][role]["copied_sums"]["retx_copied"]>0
            carrier=mode.split("-")[0] if mode.startswith("game") else "normal"
            # H3302 Game shares one logical owner across 2/4 lanes; new receipt deliberately labels carrier=game while H3299 counts game2/game4.
            pair_carrier="game" if mode.startswith("game") else "normal"
            def owner_scope(x):return x.get("role") in (None,"unknown",role) and x.get("carrier") in (None,"unknown",pair_carrier)
            tx_valid=(bool(tx) or not tx_expected) and all(owner_scope(x) and numeric(x,tx_keys) and x["exhausted"]==0 and (role_variant=="1" or x["marked"]==0) for x in tx)
            rx_valid=all(owner_scope(x) and numeric(x,rx_keys) and x.get("consistent")=="true" and x["decoded"]==x["admitted"]+x["suppressed"]+x["rejected"] and x["tracked"]==x["expired"]+x["live"] and x["recommit"]==0 and x["invalid"]==0 and x["live"]<=x["peak"]<=x["limit"] and x["ttl_ms"]>0 and x["decoded"]==0 for x in rx)
            tx_sums={k:sum(x.get(k,0) for x in tx) for k in ("marked","refused","exhausted")}
            rx_sums={k:sum(x.get(k,0) for x in rx) for k in rx_keys if k not in ("limit","ttl_ms","peak")}
            r["h3302_pair_witness"][role]={"raw":pair_rows,"tx_stop":tx,"rx_stop":rx,"tx_valid":tx_valid,"rx_valid":rx_valid,"tx_expected":tx_expected,"rx_stop_observed":bool(rx),"tx_sums":tx_sums,"rx_sums":rx_sums}
        for role,peer in (("client","server"),("server","client")):
            w=r["h3302_pair_witness"][role];p=r["h3302_pair_witness"][peer]
            actual_copy=r["retrans_witness"][peer]["copied_sums"]["actual_copied"]
            w["peer_actual_backup_copied"]=actual_copy
            w["pair_exercise"]=("LEGACY_PEER_NO_DEDUP" if PAIR=="compat" and role=="server" else "DISABLED" if role_variant=="0" else "SUPPRESSION_OBSERVED" if w["rx_sums"]["suppressed"] else "NO_DUAL_DELIVERY_WITNESS" if actual_copy and w["rx_sums"]["decoded"] else "NOT_EXERCISED")
        r["h3302_pair_receipt_qualified"]=all(w["tx_valid"] and w["rx_valid"] for w in r["h3302_pair_witness"].values())
        if PAIR=="compat":r["legacy_pair_exercised"]=bool(r["h3302_pair_witness"]["client"]["tx_sums"]["marked"] and r["retrans_witness"]["client"]["copied_sums"]["actual_copied"])
        r["middle_gate_actual"]={role:[l for l in log(role).splitlines() if "H3271_MIDDLE_ADMISSION_START" in l or "H3271_MIDDLE_ADMISSION_STOP" in l] for role in ("client","server")}
        if mode.startswith("game"):
            # H3271 is Normal-only. The real Game mailbox credit ownership
            # is witnessed by conserved admitted/served/evicted at Stop.
            r["game_work_credit_actual"]={role:[l for l in log(role).splitlines() if "WBD_M0_WORK_CREDIT_STOP " in l] for role in ("client","server")}
            def game_credit_valid(line):
                m=re.search(r"capacity=(\d+) peak=(\d+) admitted=\[(.*?)\] served=\[(.*?)\] refused=\[(.*?)\] udp_evicted=(\d+) pending=(\d+)",line)
                if not m:return False
                a=[int(n) for n in m[3].split(",")];s=[int(n) for n in m[4].split(",")]
                return len(a)==len(s)==3 and int(m[1])>0 and int(m[2])<=int(m[1]) and int(m[7])==0 and a[0]==s[0] and a[1]==s[1] and a[2]-s[2]==int(m[6])
            r["middle_gate_qualified"]=all(bool(ls) and all(game_credit_valid(l) for l in ls) for ls in r["game_work_credit_actual"].values())
            r["middle_gate_scope"]="game_work_credit_not_normal_h3271"
        else:
            r["middle_gate_qualified"]=all(bool(r["middle_gate_actual"][role]) for role in ("client","server"))
            r["middle_gate_scope"]="normal_h3271"
        r["local_ack_witness"]={role:[l for l in log(role).splitlines() if "H3301_" in l or "WBD_DUAL_TCP_WIRE" in l or "WBD_M0_TCP_PUBLISH" in l or "WBD_M0_LOCAL" in l or "TUN_WRITE" in l] for role in ("client","server")}
        r["retrans_qualified"]=all(w["copy_receipt_qualified"] and w["logical_qualified"] for w in r["retrans_witness"].values())
        r["load_progress"]={d:[sum(f["rx_bins"][i] for f in q.get("flows",[]) if f["direction"]==d) for i in range(LOAD_S)] for d in ("up","down")}
        integrity=bool(q) and len(q["flows"])==FLOWS and all(f["exact"] and f["bytes"]>0 and f["direction"]==DIRECTION for f in q["flows"])
        business=bool(q) and all(v["received"]>0 and v["accepted"]>0 for v in q["udp"].values()) and all(v in (0,1) if k=="ping-load" else v==0 for k,v in q["app_returncodes"].items()) and (r["cold_warmup_ping"].get("received") or 0)>0 and (r["post_idle_warmup_ping"].get("received") or 0)>0
        closure=len(r["stop"])==2 and all(v==0 for v in r["stop"].values()) and len(r["tun_removed"])==2 and all(r["tun_removed"].values()) and len(r["ns_cleanup"])==4 and all(r["ns_cleanup"].values())
        endpoints=all(x["qos_exact"] and x["a_state_exact"] and x["b_state_exact"] and x["c_state_exact"] and x["d_state_exact"] and x["fec_exact"] and x["carrier_receipt"] and x["shared_tun_stopped"] and x["no_probes"] and x["owner_start"]==x["owner_stop"]==1 for x in r["qos_witness"].values())
        r["dual_independent_qualified"]=masks["dual_independent_qualified"]
        r["business_qualification"]=bool(integrity and business and closure and endpoints and r["sample_qualification"] and r["client_affinity_qualified"] and r["server_affinity_qualified"] and r["rx_witness_qualified"] and r["physical_sample_qualified"] and r["retrans_qualified"] and r["h3302_pair_receipt_qualified"] and r["middle_gate_qualified"] and not r["errors"] and r.get("phase")=="complete")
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
        r["raw_credit_witness"]={role:[l for l in log(role).splitlines() if "H3305_" in l] for role in ("client","server")}
        expected_backend="l4" if variant=="2" else "raw"
        r["backend_qualified"]=r["qos_witness"]["client"]["actual_backend"]==expected_backend and r["qos_witness"]["server"]["actual_backend"]=="l4"
        try:
            r["raw_engine_receipts"]={role:raw_engine_receipt(log(role),role,role=="client" and variant!="2",role=="client" and variant=="1") for role in ("client","server")}
            r["raw_fd_receipts"]={role:raw_fd_receipt(log(role),role,role=="client" and variant=="1") for role in ("client","server")}
            r["l4_reference_witness"]={role:l4_witness(log(role)) for role in ("client","server") if role=="server" or variant=="2"}
            r["raw_engine_qualified"]=True
        except (AssertionError,KeyError,ValueError) as exc:
            r["raw_engine_qualified"]=False;r["raw_engine_error"]=repr(exc)
        r["qualification"]=r["business_qualification"] and r["backend_qualified"] and r["raw_engine_qualified"]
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
        assert os.environ.get("GITHUB_REF")==expected_ref and expected_ref=="refs/heads/experiment/m0-h3303-win-uplink-adaptive"
        assert re.fullmatch(r"[0-9a-f]{40}",source)
        assert PAIR=="raw-credit"
        assert len(order)==3 and set(order)=={"0","1","2"} and abs(order.index("0")-order.index("1"))==1
        assert mode=="fixed" and GE==20 and DIRECTION in ("up","down") and SCHED=="flow-fair" and PRESSURE and FLOWS==2 and LOAD_S==60
        assert D_FLAG=="WBD_H3288_SPARSE_ISOLATION"
        m=json.loads((root/"manifest.json").read_text())
        assert m["source_sha"]==source and m["architecture"]==platform.machine() and m["production_release"] is True and m["test_probe_exports"] is False
        assert set(m["rust_features"])=={"m0_v4_embedded_go","fec2_product_record","native_fec_acceleration"}
        for n,h in m["sha256"].items():
            assert hashlib.sha256((root/n).read_bytes()).hexdigest()==h,n
        out.mkdir(parents=True,exist_ok=True)
        results=[];all_arms=[]
        for i,arm in enumerate(order):
            path=out/f"{i:02}-{arm}";rc=runner(root,path,source,source,mode,"ge",arm)
            results.append({"arm":arm,"rc":rc,"receipt":str(path/"receipt.json")})
            # Continue only this fixture's independently cleaned fresh namespaces, not a failed leaked process.
            receipt=json.loads((path/"receipt.json").read_text())
            all_arms.append(receipt)
            if not receipt.get("ns_cleanup") or not all(receipt["ns_cleanup"].values()) or "FORCED" in receipt.get("stop",{}).values():
                break
        offer_match={}
        completed=[x for x in all_arms if x.get("cycles")]
        if len(completed)==len(order):
            labels=completed[0]["cycles"][0]["udp"]
            for label in labels:
                offered=[x["cycles"][0]["udp"][label]["accepted"] for x in completed]
                offer_match[label]={"offered":offered,"within_7pct":bool(max(offered)) and min(offered)>=.93*max(offered)}
        capacity_match={}
        raw_arms=[x for x in all_arms if not x.get("reference_only")]
        if len(raw_arms)==2:
            for role in ("client","server"):
                cap=[sorted(int(m.group(1)) for l in arm.get("native_receipts",{}).get(role,[]) if "WBD_M0_WORK_CREDIT_STOP" in l and (m:=re.search(r"\bcapacity=(\d+)",l))) for arm in raw_arms]
                capacity_match[role]={"actual_credit_capacity_by_arm":cap,"unchanged":bool(cap[0] and cap[0]==cap[1])}
        capacity_exact=len(capacity_match)==2 and all(v["unchanged"] for v in capacity_match.values())
        affinity_exact=len(all_arms)==3 and all(x.get("cpu_masks")==all_arms[0].get("cpu_masks") for x in all_arms)
        fixed_offer_match={}
        if RATE_MODE=="fixed" and len(completed)==2:
            per_flow=[]
            for a,b in zip(completed[0]["cycles"][0]["flows"],completed[1]["cycles"][0]["flows"]):
                assert a["flow"]==b["flow"] and a["target_bps"]==b["target_bps"]
                offer=[a["tx_window_bytes"],b["tx_window_bytes"]]
                per_flow.append({"flow":a["flow"],"actual":offer,"within_2pct":min(offer)>=.98*max(offer) if max(offer) else False})
            fixed_offer_match={"per_flow":per_flow,"formed":all(x.get("fixed_offer_qualification",{}).get("formed",False) for x in completed) and len(per_flow)==FLOWS and all(x["within_2pct"] for x in per_flow)}
        save(out/"pair-summary.json",{"fixed_offer_match":fixed_offer_match,"rate_mode":RATE_MODE,"pair":PAIR,"source":source,"mode":mode,"direction":DIRECTION,"scheduler":SCHED,"pressure":PRESSURE,"order":order,"results":results,"actual_offer_match":offer_match,"capacity_match":capacity_match,"game_rx_witness_by_arm":[x.get("game_rx_witness",{}) for x in all_arms],"retrans_witness_by_arm":[x.get("retrans_witness",{}) for x in all_arms],"pair_witness_by_arm":[x.get("h3302_pair_witness",{}) for x in all_arms],"affinity_exact":affinity_exact,"dual_independent_qualified":all(x.get("dual_independent_qualified",False) for x in all_arms),"ge":GE,"no_retry_for_unformed_pressure":True})
        raise SystemExit(0 if len(results)==len(order) and all(x["rc"]==0 for x in results) and (PAIR=="compat" or (capacity_exact and affinity_exact)) else 1)
