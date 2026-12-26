#!/usr/bin/env python3
"""Real Wintun/L4 mixed load, fixture only. TCP stays active during UDP ramp."""
import concurrent.futures, contextlib, hashlib, json, os, pathlib, re, signal, socket, struct, subprocess, sys, time, threading
from m0_winxdp_pressure_tcp import exchange
import m0_udp_up_capacity as udp_fixture
from m0_udp_up_capacity import receive_bound

SCENARIOS={
    "ramp":(60,0,1200,[("tcp-only",0,10,0,1),("mixed-paced",10,20,40,1),("mixed-burst",20,30,40,32),("mixed-pressure",30,50,400,32),("recovery",50,60,0,1)]),
    "daily50":(30,50,128,[("daily50-paced",0,15,1,1),("daily50-burst",15,30,1,32)]),
    "daily100":(30,100,512,[("daily100-paced",0,15,5,1),("daily100-burst",15,30,5,32)]),
    "game-small":(30,0,128,[("small-paced",0,15,1,1),("small-burst",15,30,1,32)]),
}
# H3208 source-pressure observation. Definition must be available to both
# child processes: wsl.exe does not inherit arbitrary Windows environment
# variables. The explicit scenario argv is the data contract; only run_mode's
# host-side opt-in below can schedule this extra scenario automatically.
SCENARIOS["weak-up"]=(40,0,192,[("weak-up",0,40,2,1)])
SCENARIOS["weak-up-health"]=(40,12,192,[("weak-up-health",0,40,2,1)])
SCENARIOS["weak-up-cap4"]=(40,4,192,[("weak-up-cap4",0,40,2,1)])
SCENARIOS["weak-up-pps"]=(40,0,64,[("tcp-only",0,5,0,1),("pps31250",5,15,16,32),("pps62500",15,25,32,32),("pps93750",25,35,48,32),("recovery",35,40,0,1)])
SCENARIOS["pps64"]=(40,0,64,[
    ("tcp-only",0,5,0,1),
    ("pps31250",5,15,16,32),
    ("pps62500",15,25,32,32),
    ("pps93750",25,35,48,32),
    ("recovery",35,40,0,1),
])

def scenario_spec(scenario):
    setup(scenario)
    return {"scenario":scenario,"seconds":SECONDS,"tcp_rate":TCP_RATE,
            "udp_size":SIZE,"max_udp_rate_bps":RATE,"sample_stride":STRIDE,
            "phases":[list(phase) for phase in PHASES],"tcp_flows":4 if scenario.startswith("weak-up") else 1}

def h3208_windows_process_affinity(proc,out):
    """Constrain ONLY the original test-owned Go+Rust process, not the host."""
    if os.environ.get("WBD_H3208_WIN_PPS")!="1":return
    import ctypes
    from ctypes import wintypes
    if os.name!="nt" or proc.poll() is not None:raise RuntimeError("H3208 affinity needs original live Windows product process")
    wanted=os.environ.get("WBD_H3208_WIN_CORES","all")
    if wanted not in ("all","1"):raise RuntimeError("unsupported H3208 Windows core arm")
    kernel=ctypes.WinDLL("kernel32",use_last_error=True)
    get=kernel.GetProcessAffinityMask
    get.argtypes=[ctypes.c_void_p,ctypes.POINTER(ctypes.c_size_t),ctypes.POINTER(ctypes.c_size_t)]
    get.restype=wintypes.BOOL
    set_mask=kernel.SetProcessAffinityMask
    set_mask.argtypes=[ctypes.c_void_p,ctypes.c_size_t]
    set_mask.restype=wintypes.BOOL
    # Existing subprocess handle, same as the native 1Hz sampler. Never
    # enumerate/modify unrelated app, WSL, generator or host processes.
    handle=ctypes.c_void_p(int(proc._handle))
    def read():
        proc_mask,sys_mask=ctypes.c_size_t(),ctypes.c_size_t()
        if not get(handle,ctypes.byref(proc_mask),ctypes.byref(sys_mask)):
            raise ctypes.WinError(ctypes.get_last_error())
        if not proc_mask.value or not sys_mask.value:raise RuntimeError("H3208 no single processor-group mask")
        return proc_mask.value,sys_mask.value
    before,system=read()
    allowed=before&system
    if not allowed:raise RuntimeError("H3208 no allowed logical processor")
    requested=before
    if wanted=="1":
        # Highest eligible bit keeps processor zero available to the host.
        requested=1 << (allowed.bit_length()-1)
        if not set_mask(handle,requested):raise ctypes.WinError(ctypes.get_last_error())
    observed,system_after=read()
    if observed!=requested or system_after!=system:raise RuntimeError("H3208 process mask readback mismatch")
    receipt={"scope":"ORIGINAL_TEST_GO_RUST_PROCESS_ONLY","pid":proc.pid,
        "arm":wanted,"original_mask":hex(before),"requested_mask":hex(requested),
        "observed_mask":hex(observed),"system_mask":hex(system),
        "original_logical_cpus":before.bit_count(),"observed_logical_cpus":observed.bit_count(),
        "monotonic_s":time.monotonic()}
    (out/"h3208-windows-affinity.json").write_text(json.dumps(receipt,indent=2)+"\n")
    print("H3208_WINDOWS_AFFINITY "+json.dumps(receipt,sort_keys=True),flush=True)

def setup(scenario):
    global SECONDS,TCP_RATE,SIZE,PHASES,RATE,PADDING,STRIDE
    SECONDS,TCP_RATE,SIZE,PHASES=SCENARIOS[scenario]
    RATE=max(p[3] for p in PHASES)*1_000_000
    PADDING=b"U"*(SIZE-8)
    STRIDE=64 if SIZE<=512 else 1024
    udp_fixture.SIZE=SIZE
    udp_fixture.PADDING=PADDING

def udp_send(sock,start):
    seq=0
    bins=[0]*SECONDS
    cpu=time.process_time()
    for _,lo,hi,mbps,burst in PHASES:
        if not mbps:
            time.sleep(max(0,start+hi-time.monotonic()))
            continue
        rate=mbps*1_000_000
        initial=seq
        limit=initial+rate*(hi-lo)//(8*SIZE)
        while seq<limit and time.monotonic()<start+hi:
            deadline=start+lo+(seq-initial)*8*SIZE/rate
            delay=deadline-time.monotonic()
            if delay>0:
                time.sleep(min(delay,.002))
                continue
            for _ in range(min(burst,limit-seq)):
                if time.monotonic()>=start+hi:break
                second=int(time.monotonic()-start)
                packet=struct.pack("!Q",seq)+(struct.pack("!Q",time.perf_counter_ns())+PADDING[8:] if seq%STRIDE==0 else PADDING)
                assert sock.send(packet)==SIZE
                bins[second]+=1;seq+=1
    return {"sent":seq,"tx_bins":bins,"app_cpu_s":time.process_time()-cpu}

def clock_sync(u,windows,marker):
    # QPC on Windows; high-resolution perf_counter on Linux.
    # With nonnegative transit, t3-t4 <= server-minus-win <= t2-t1.
    bounds=[]
    for i in range(8):
        request=marker+bytes([i])
        if windows:
            t1=time.perf_counter_ns();u.send(request)
            reply=u.recv(128);t4=time.perf_counter_ns()
            assert reply[:-16]==request
            t2,t3=struct.unpack("!QQ",reply[-16:])
            lo,hi=t3-t4,t2-t1
            assert lo<=hi,(lo,hi)
            bounds.append((lo,hi))
        else:
            got=u.recv(128);t2=time.perf_counter_ns()
            assert got==request
            t3=time.perf_counter_ns();u.send(request+struct.pack("!QQ",t2,t3))
    if windows:
        lo,hi=min(bounds,key=lambda p:p[1]-p[0])
        offset=(lo+hi)//2;uncertainty=(hi-lo+1)//2
        u.send(struct.pack("!qQ",offset,uncertainty));assert u.recv(128)==marker
    else:
        offset,uncertainty=struct.unpack("!qQ",u.recv(16));u.send(marker)
    return offset,uncertainty

def clock_sync_tcp(t,windows,marker):
    # One additional control-only TCP socket; never counted as a business flow.
    # Original UDP timestamp handshake is not reliable on real GE20.
    def exact(n):
        data=b""
        while len(data)<n:
            x=t.recv(n-len(data))
            if not x:raise RuntimeError("clock control EOF")
            data+=x
        return data
    bounds=[]
    for i in range(2):
        request=marker+bytes([i])
        if windows:
            t1=time.perf_counter_ns();t.sendall(request)
            reply=exact(len(request)+16);t4=time.perf_counter_ns()
            assert reply[:-16]==request
            t2,t3=struct.unpack("!QQ",reply[-16:])
            lo,hi=t3-t4,t2-t1
            assert lo<=hi
            bounds.append((lo,hi))
        else:
            assert exact(len(request))==request
            t2=time.perf_counter_ns();t3=time.perf_counter_ns()
            t.sendall(request+struct.pack("!QQ",t2,t3))
    if windows:
        lo,hi=min(bounds,key=lambda p:p[1]-p[0])
        offset=(lo+hi)//2;uncertainty=(hi-lo+1)//2
        t.sendall(struct.pack("!qQ",offset,uncertainty));assert exact(len(marker))==marker
    else:
        offset,uncertainty=struct.unpack("!qQ",exact(16));t.sendall(marker)
    return offset,uncertainty

def read_exact(sock,n):
    buf=bytearray()
    while len(buf)<n:
        chunk=sock.recv(n-len(buf))
        if not chunk:raise RuntimeError("stream identity EOF")
        buf.extend(chunk)
    return bytes(buf)

def flow_identity_preamble(marker,idx):
    # Fixed length is derived from the shared per-run token; no business bytes.
    return b"H3228-FLOW\x00"+marker+struct.pack("!I",idx)

def accept_identified_flows(listener,marker,count):
    by_id={}
    for _ in range(count):
        t,_=listener.accept()
        t.settimeout(30)
        try:
            header=read_exact(t,len(flow_identity_preamble(marker,0)))
            idx=struct.unpack("!I",header[-4:])[0]
            assert idx<count and idx not in by_id and header==flow_identity_preamble(marker,idx),("invalid/duplicate TCP flow ID",idx)
            t.sendall(header)
            by_id[idx]=t
        except BaseException:
            t.close()
            for opened in by_id.values():opened.close()
            raise
    return [by_id[idx] for idx in range(count)]

def child(role,direction,local,remote,gate,token,scenario):
    setup(scenario)
    windows=role=="windows"
    sending=(direction=="up")==windows
    listener=None
    flow_count=4 if scenario.startswith("weak-up") else 1
    tcp_sockets=[]
    control=None
    identified=scenario.startswith("weak-up")
    marker=token.encode()
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as u:
        u.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,4*1024*1024)
        u.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,1024*1024)
        u.bind((local,45901))
        u.settimeout(25)
        if windows:
            for idx in range(flow_count+(1 if identified else 0)):
                t=socket.socket(socket.AF_INET,socket.SOCK_STREAM)
                t.settimeout(30);t.bind((local,0));t.connect((remote,45902));tcp_sockets.append(t)
                if identified:t.sendall(flow_identity_preamble(marker,idx))
            if identified:
                for idx,t in enumerate(tcp_sockets):
                    header=flow_identity_preamble(marker,idx)
                    assert read_exact(t,len(header))==header,("TCP identity not echoed",idx)
            u.connect((remote,45901))
            marker=token.encode()
            if not scenario.startswith("weak-up"):u.send(marker);assert u.recv(128)==marker
        else:
            listener=socket.socket(socket.AF_INET,socket.SOCK_STREAM)
            listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
            listener.bind((local,45902));listener.listen(flow_count+1);listener.settimeout(30)
            print("H2947_SERVER_LISTEN",flush=True)
            if identified:tcp_sockets=accept_identified_flows(listener,marker,flow_count+1)
            else:
                for _ in range(flow_count):
                    t,_=listener.accept();tcp_sockets.append(t)
            listener.close()
            marker=token.encode()
            if scenario.startswith("weak-up"):u.connect((remote,45901))
            else:
                data,peer=u.recvfrom(128);assert data==marker
                u.connect(peer);u.send(marker)
        if scenario.startswith("weak-up"):control=tcp_sockets.pop();control.settimeout(30)
        offset,uncertainty=(clock_sync_tcp(control,windows,marker+b"-pre") if control else clock_sync(u,windows,marker+b"-pre"))
        with contextlib.ExitStack() as stack:
            if control:stack.enter_context(control)
            for t in tcp_sockets:
                stack.enter_context(t)
                t.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,16*1024*1024)
                t.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,64*1024*1024)
            print("H2947_LOAD_READY",flush=True)
            until=time.monotonic()+(100 if scenario.startswith("weak-up") else 40)
            while not pathlib.Path(gate).exists():
                assert time.monotonic()<until,"gate timeout"
                time.sleep(.01)
            start=time.monotonic()+.25;epoch=time.time()+.25
            time.sleep(max(0,start-time.monotonic()))
            u.settimeout(2 if sending else .5)
            os.environ["WBD_W3_WEAK_MATRIX"]="1"
            with concurrent.futures.ThreadPoolExecutor(max_workers=flow_count+1) as pool:
                fut=pool.submit(udp_send,u,start) if sending else pool.submit(receive_bound,u,local,count_limit=RATE*SECONDS//(8*SIZE),routed_window=(start,SECONDS,RATE,12),sample_stride=STRIDE,clock_offset_ns=(-offset if windows else offset),sample_clock_ns=time.perf_counter_ns)
                jobs=[pool.submit(exchange,t,SECONDS,TCP_RATE,sending,not sending,windows,app_pacing=TCP_RATE>0,on_window_start=lambda _:None) for t in tcp_sockets]
                flows=[j.result(timeout=170) for j in jobs]
                if identified:
                    for idx,flow in enumerate(flows):flow["flow_id"]=idx
                tcp=flows[0] if flow_count==1 else aggregate_tcp(flows)
                udp=fut.result(timeout=30)
            # Both data loops must have finished before any post-calibration
            # packet can reach the business receiver.
            pathlib.Path(gate+"."+role+"-post").write_text(token)
            other="linux" if windows else "windows"
            until=time.monotonic()+45
            while not pathlib.Path(gate+"."+other+"-post").exists():
                assert time.monotonic()<until,"post-clock gate timeout"
                time.sleep(.01)
            u.settimeout(10)
            post_offset,post_uncertainty=(clock_sync_tcp(control,windows,marker+b"-post") if control else clock_sync(u,windows,marker+b"-post"))
            print(json.dumps({"role":role,"direction":direction,"scenario":scenario,"start_epoch":epoch,"tcp":tcp,"udp":udp,"clock_offset_server_minus_windows_ns":offset,"clock_uncertainty_ns":uncertainty,"post_clock_offset_ns":post_offset,"post_clock_uncertainty_ns":post_uncertainty,"clock_resolution_s":time.get_clock_info("perf_counter").resolution}),flush=True)

def aggregate_tcp(flows):
    def digest(key):
        return hashlib.sha256("".join(x[key] for x in flows).encode()).hexdigest()
    return {"flows":flows,"sent":sum(x["sent"] for x in flows),"received":sum(x["received"] for x in flows),
            "tx_sha256":digest("tx_sha256"),"rx_sha256":digest("rx_sha256"),
            "rx_end":"eof" if all(x["rx_end"]=="eof" for x in flows) else "incomplete",
            "errors":[e for x in flows for e in x["errors"]],
            "rx_bytes_per_second":[sum(x["rx_bytes_per_second"][i] for x in flows) for i in range(SECONDS)]}

def icmp_checksum(packet):
    if len(packet)&1:packet+=b"\x00"
    total=sum(struct.unpack("!%dH"%(len(packet)//2),packet))
    while total>>16:total=(total&0xffff)+(total>>16)
    return (~total)&0xffff

def echo_packet(ident,seq,payload):
    packet=struct.pack("!BBHHH",8,0,0,ident,seq)+payload
    return struct.pack("!BBHHH",8,0,icmp_checksum(packet),ident,seq)+payload

def echo_reply_matches(packet,peer,source,destination,ident,seq,payload):
    # Windows raw IPv4 sockets return the IPv4 header followed by ICMP.
    if len(packet)<28 or packet[0]>>4!=4 or peer!=destination:return False
    ihl=(packet[0]&15)*4
    total=struct.unpack("!H",packet[2:4])[0]
    if ihl<20 or total!=ihl+8+len(payload) or len(packet)<total or packet[9]!=1:return False
    if packet[12:16]!=socket.inet_aton(destination) or packet[16:20]!=socket.inet_aton(source):return False
    if struct.unpack("!H",packet[6:8])[0]&0x3fff:return False
    body=packet[ihl:total]
    kind,code,_,r_id,r_seq=struct.unpack("!BBHHH",body[:8])
    return (kind,code,r_id,r_seq)==(0,0,ident,seq) and body[8:]==payload and icmp_checksum(body)==0

SHORT_PORT=16440
SHORT_COUNT=80
SHORT_DEADLINE_S=8.0
SHORT_REQ=128
SHORT_RESP=4096

def short_payload(i,tag,n,token):
    ident=i.to_bytes(4,"big")
    block=hashlib.sha256(ident+tag+token.encode()).digest()
    return ident+(block*((n-4+31)//32))[:n-4]

def short_recv(s,n,deadline,row,key,stamp):
    out=bytearray()
    while len(out)<n:
        remaining=deadline-time.monotonic()
        if remaining<=0:raise TimeoutError("short deadline")
        s.settimeout(remaining)
        b=s.recv(n-len(out))
        if not b: raise EOFError("early_eof")
        if not out:row[key+"_first"]=stamp()
        out.extend(b)
        row[key+"_bytes"]=len(out)
        if key=="request" and len(out)>=4:
            row["id"]=int.from_bytes(out[:4],"big")
    row[key+"_complete"]=stamp()
    return bytes(out)

def short_eof(s,deadline):
    remaining=deadline-time.monotonic()
    if remaining<=0:raise TimeoutError("short deadline")
    s.settimeout(remaining)
    if s.recv(1):raise ValueError("trailing_bytes")

def short_peer(role,gate,local,remote,token):
    global SECONDS
    SECONDS=40
    gate=pathlib.Path(gate)
    req,resp=SHORT_REQ,SHORT_RESP
    records=[];threads=[];lock=threading.Lock();active=0;peak=0
    def run(fn,*args):
        nonlocal active,peak
        with lock:
            active+=1;peak=max(peak,active)
            assert active<=(17 if role=='client' else SHORT_COUNT),(role,active)
        def worker():
            nonlocal active
            try:fn(*args)
            finally:
                with lock:active-=1
        t=threading.Thread(target=worker);t.start();threads.append(t)
    def waitgate():
        timeout=time.monotonic()+80
        while True:
            if time.monotonic()>timeout:raise TimeoutError("short gate")
            if gate.exists():
                mark=gate.read_text()
                if mark==token:return time.monotonic_ns()+250_000_000
                assert not mark,"wrong short gate token"
            time.sleep(.005)
    def stamp():return (time.monotonic_ns()-start_ns)/1e6
    if role=="origin":
        def serve(s,accepted):
            row={"id":None,"status":"incomplete","stage":"request","accept":accepted}
            with s:
                end=min(start+SECONDS+SHORT_DEADLINE_S+1,time.monotonic()+SHORT_DEADLINE_S+1)
                try:
                    b=short_recv(s,req,end,row,"request",stamp)
                    i=row["id"]
                    if not 0<=i<SHORT_COUNT or b!=short_payload(i,b"request",req,token):raise ValueError("request_mismatch")
                    row["request_exact"]=True
                    row["stage"]="request_fin";short_eof(s,end);row["request_fin"]=stamp()
                    row["stage"]="response_write";s.settimeout(max(.0001,end-time.monotonic()))
                    s.sendall(short_payload(i,b"response",resp,token));row["response_written"]=stamp()
                    row["stage"]="response_fin";s.shutdown(socket.SHUT_WR);row["response_fin"]=stamp()
                    row["status"]="sent"
                except Exception as e:row["status"]=type(e).__name__;row["detail"]=str(e)
            row["end"]=stamp();records.append(row)
        with socket.socket(socket.AF_INET,socket.SOCK_STREAM) as listener:
            listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
            listener.bind((local,SHORT_PORT));listener.listen(128);listener.settimeout(.2)
            print("SHORT_READY",flush=True);start_ns=waitgate();start=start_ns/1e9
            while time.monotonic()<start+SECONDS+SHORT_DEADLINE_S+1:
                try:s,_=listener.accept()
                except socket.timeout:continue
                run(serve,s,stamp())
    else:
        def transact(i,planned):
            end=planned+SHORT_DEADLINE_S
            row={"id":i,"scheduled":(planned-start)*1e3,"begin":stamp(),"status":"incomplete","stage":"connect"}
            row["schedule_late_ms"]=max(0,row["begin"]-row["scheduled"])
            try:
                with socket.socket(socket.AF_INET,socket.SOCK_STREAM) as s:
                    s.setsockopt(socket.IPPROTO_TCP,socket.TCP_NODELAY,1)
                    s.settimeout(max(.0001,end-time.monotonic()))
                    s.bind((local,0));s.connect((remote,SHORT_PORT));row["connected"]=stamp()
                    row["stage"]="send";s.settimeout(max(.0001,end-time.monotonic()))
                    s.sendall(short_payload(i,b"request",req,token));row["request_written"]=stamp()
                    s.shutdown(socket.SHUT_WR);row["request_fin"]=stamp()
                    row["stage"]="response"
                    if short_recv(s,resp,end,row,"response",stamp)!=short_payload(i,b"response",resp,token):raise ValueError("response_mismatch")
                    row["response_exact"]=True;row["stage"]="response_fin"
                    short_eof(s,end);row["response_fin"]=stamp()
                    if time.monotonic()>end:raise TimeoutError("short deadline")
                    row["status"]="ok"
            except Exception as e:row["status"]=type(e).__name__;row["detail"]=str(e)
            row["end"]=stamp();row["scheduled_to_end_ms"]=row["end"]-row["scheduled"];records.append(row)
        print("SHORT_READY",flush=True);start_ns=waitgate();start=start_ns/1e9
        for i in range(SHORT_COUNT):
            planned=start+.25+i*.5
            time.sleep(max(0,planned-time.monotonic()))
            run(transact,i,planned)
    for t in threads:t.join()
    print(json.dumps({"records":records,"req_bytes":req,"resp_bytes":resp,"native_gate_ns":start_ns,
                      "clock_scope":"local monotonic only","role":role,"token":token,"max_active":peak}),flush=True)

def short_report(origin,client,token):
    a,b=last_json(origin),last_json(client)
    assert a["role"]=="origin" and b["role"]=="client" and a["token"]==b["token"]==token
    assert a["req_bytes"]==b["req_bytes"]==128 and a["resp_bytes"]==b["resp_bytes"]==4096
    rows=b["records"];assert sorted(r["id"] for r in rows)==list(range(SHORT_COUNT))
    assert all(r["status"] not in ("ValueError","AssertionError") for r in rows+a["records"]),(a,b)
    origins={r["id"]:r for r in a["records"] if r["id"] is not None}
    assert len(origins)==sum(r["id"] is not None for r in a["records"])
    assert all(0<=i<SHORT_COUNT for i in origins)
    good=[r for r in rows if r["status"]=="ok"]
    sent=[i for i,r in origins.items() if r["status"]=="sent" and r.get("request_exact")]
    assert all(r.get("response_exact") and r["id"] in sent for r in good)
    def pct(vals):
        vals=sorted(vals)
        return {str(q):vals[max(0,(len(vals)*q+99)//100-1)] for q in (50,95,99,100)} if vals else {}
    failures={}
    for r in rows:
        if r["status"]!="ok":
            k=r["stage"]+":"+r["status"];failures[k]=failures.get(k,0)+1
    return {"attempts":len(rows),"success2":sum(r["scheduled_to_end_ms"]<=2000 for r in good),
            "success5":sum(r["scheduled_to_end_ms"]<=5000 for r in good),
            "success8":sum(r["scheduled_to_end_ms"]<=8000 for r in good),"success":len(good),"server_sent":len(sent),
            "failures":failures,"latency_ms":pct([r["scheduled_to_end_ms"] for r in good]),
            "schedule_late_ms":pct([r["schedule_late_ms"] for r in rows]),"peak_active":[b["max_active"],a["max_active"]],
            "clock":"separate local monotonic; no cross-OS stage subtraction","req_bytes":128,"resp_bytes":4096}

def gateway_ping(seconds,start,output):
    # One owned administrator raw socket bound to the tunnel address. No
    # subprocess ping.exe and no host-dependent early timeout. A timeout is
    # recorded only when the actual monotonic 900ms deadline is reached.
    assert os.name=="nt" and seconds>0 and seconds<=65535
    source,destination="10.66.0.2","10.66.0.1"
    samples=[]
    ident=int.from_bytes(os.urandom(2),"big") or 1
    nonce=os.urandom(16)
    with socket.socket(socket.AF_INET,socket.SOCK_RAW,socket.IPPROTO_ICMP) as sock:
        sock.bind((source,0))
        assert sock.getsockname()[0]==source
        for i in range(seconds):
            time.sleep(max(0,start+i-time.monotonic()))
            seq=i+1
            payload=nonce+struct.pack("!Q",seq)+os.urandom(8)
            request=echo_packet(ident,seq,payload)
            ts=time.monotonic();epoch=time.time()
            assert sock.sendto(request,(destination,0))==len(request)
            deadline=ts+.900
            accepted=None;unmatched=0;early_timeout=0
            while True:
                remaining=deadline-time.monotonic()
                if remaining<=0:break
                sock.settimeout(remaining)
                try:
                    packet,peer=sock.recvfrom(65535)
                except socket.timeout:
                    if time.monotonic()<deadline:early_timeout+=1
                    continue
                received=time.monotonic()
                if received>deadline:break
                if echo_reply_matches(packet,peer[0],source,destination,ident,seq,payload):
                    accepted=received
                    break
                unmatched+=1
            end=time.monotonic();end_epoch=time.time()
            if accepted is None:assert end>=deadline,("premature ICMP timeout",i,end-ts)
            samples.append({"i":i,"id":ident,"seq":seq,"offset_s":ts-start,"send_epoch_s":epoch,
                            "end_epoch_s":end_epoch,"elapsed_s":end-ts,"deadline_s":.900,
                            "rtt_ms":(accepted-ts)*1000 if accepted is not None else None,
                            "lt":bool(accepted is not None and accepted-ts<.001),
                            "timeout":accepted is None,"unmatched":unmatched,"early_socket_timeouts":early_timeout})
    vals=sorted(x["rtt_ms"] for x in samples if x["rtt_ms"] is not None)
    def percentile(q):
        return vals[max(0,(q*len(vals)+99)//100-1)] if vals else None
    result={"sent":len(samples),"received":len(vals),"loss":len(samples)-len(vals),
            "p50_ms":percentile(50),"p95_ms":percentile(95),"p99_ms":percentile(99),
            "samples":samples,"source":source,"destination":destination,"method":"persistent bound IPv4 raw ICMP",
            "echo_id":ident,"timeout_ms":900}
    output.write_text(json.dumps(result,indent=2)+"\n")
    return result

def sample_router_child(gate_path,out_path):
    # Root of the isolated fixture WSL router, not the native endpoint.
    # One local process and at most two tc readbacks per second.
    gate=pathlib.Path(gate_path);path=pathlib.Path(out_path)
    assert not gate.exists() and not path.exists()
    def read(dev):
        t0=time.monotonic_ns()
        rows=json.loads(subprocess.check_output(["tc","-s","-j","qdisc","show","dev",dev],text=True,timeout=3))
        t1=time.monotonic_ns()
        q,=[v for v in rows if v.get("kind")=="netem" and v.get("handle")=="42:" and v.get("parent")=="41:2"]
        return {"t0_ns":t0,"t1_ns":t1,**{k:q[k] for k in ("bytes","packets","drops","backlog","qlen","overlimits","requeues")}}
    print("H3220_TC_SAMPLE_READY",flush=True)
    deadline=time.monotonic()+100
    while not gate.exists():
        if time.monotonic()>deadline:raise RuntimeError("tc sample missing original gate")
        time.sleep(.005)
    gate_seen=time.monotonic_ns()
    result={"gate_mtime_ns":gate.stat().st_mtime_ns,"gate_seen_ns":gate_seen,"business_start_estimate_ns":gate_seen+250000000,"period_s":1,"samples":[]}
    try:
        for i in range(41):
            due=gate_seen+250000000+i*1000000000
            time.sleep(max(0,(due-time.monotonic_ns())/1e9))
            result["samples"].append({"i":i,"wall_ns":time.time_ns(),"due_ns":due,"up":read("l4router0"),"down":read("eth0")})
    finally:
        path.write_text(json.dumps(result,indent=2)+"\n")
    assert len(result["samples"])==41
    print("H3220_TC_SAMPLE_COMPLETE",flush=True)

@contextlib.contextmanager
def sample_router_window(root,out,unix,ready,gate,tag=''):
    if os.environ.get("WBD_H3220_WIRE_TEST")!="1":
        yield
        return
    script=root/"tools"/"m0_h2955_wl_mixed.py"
    suffix="-"+tag if tag else ""
    log=out/("h3220-router-1hz"+suffix+".log");result=out/("h3220-router-1hz"+suffix+".json")
    with log.open("w") as f:
        p=subprocess.Popen(["wsl.exe","-d","Ubuntu","-u","root","--","python3","-u",unix(script),
            "--tc-sample",unix(gate),unix(result)],stdout=f,stderr=subprocess.STDOUT)
        try:
            ready(log,"H3220_TC_SAMPLE_READY",p,15)
            yield
        finally:
            try:assert p.wait(timeout=55)==0,"router 1Hz sampler failed"
            except subprocess.TimeoutExpired:p.terminate();raise
    sample=json.loads(result.read_text())
    assert len(sample["samples"])==41 and "H3220_TC_SAMPLE_COMPLETE" in log.read_text(),sample

def capture_icmp_child(stop_path):
    assert os.name!="nt"
    links=subprocess.check_output(["ip","-4","-o","addr","show","dev","wbdwl4"],text=True,timeout=5)
    assert re.search(r"\binet 10\.66\.0\.1/",links),links
    stop=pathlib.Path(stop_path)
    assert not stop.exists()
    with subprocess.Popen(["tcpdump","--immediate-mode","-n","-l","-tt","-s","96","-c","256","-i","wbdwl4",
        "icmp and ((src host 10.66.0.2 and dst host 10.66.0.1 and icmp[0] = 8) or (src host 10.66.0.1 and dst host 10.66.0.2 and icmp[0] = 0))"]) as p:
        deadline=time.monotonic()+220
        try:
            while not stop.exists() and p.poll() is None and time.monotonic()<deadline:
                time.sleep(.05)
            assert stop.exists() and p.poll() is None,"capture ended before owned Stop"
        finally:
            if p.poll() is None:
                p.send_signal(signal.SIGINT)
                try:p.wait(timeout=5)
                except subprocess.TimeoutExpired:p.kill();p.wait()
        assert p.returncode==0,p.returncode
    print("H3220_ICMP_CAPTURE_OWNED_STOP",flush=True)

@contextlib.contextmanager
def capture_icmp(root,out,server_cmd,unix,ready,tag):
    if os.environ.get("WBD_H3220_WIRE_TEST")!="1":
        yield
        return
    assert tag in ("clean","idle","load") or os.environ.get("WBD_H3245_UNLIMITED")=="1" and re.fullmatch(r"load-weak-up(?:-pps|-health)?-(?:up|down)",tag)
    script=root/"tools"/"m0_h2955_wl_mixed.py"
    log=out/("h3220-icmp-"+tag+".log")
    stop=out/("h3220-icmp-"+tag+".stop")
    assert not stop.exists()
    subprocess.check_call(server_cmd("sh","-c","command -v tcpdump"),timeout=10)
    with log.open("w") as f:
        p=subprocess.Popen(server_cmd("python3","-u",unix(script),"--icmp-witness",unix(stop)),stdout=f,stderr=subprocess.STDOUT)
        try:
            ready(log,"listening on wbdwl4",p,15)
            yield
        finally:
            # SIGINT immediately after the final Ping can race libpcap delivery.
            # Immediate mode plus this short grace ensures final captured reply
            # is written before stopping the owned process, not a retry.
            time.sleep(1.0)
            stop.touch()
            try:
                assert p.wait(timeout=15)==0,"owned ICMP capture unsuccessful"
            except subprocess.TimeoutExpired:
                p.terminate()
                raise
            finally:
                if p.poll()==0:stop.unlink(missing_ok=True)
    text=log.read_text(errors="replace")
    requests=[l for l in text.splitlines() if "10.66.0.2 > 10.66.0.1: ICMP echo request" in l]
    replies=[l for l in text.splitlines() if "10.66.0.1 > 10.66.0.2: ICMP echo reply" in l]
    drops=re.search(r"(\d+) packets? dropped by kernel",text)
    assert "H3220_ICMP_CAPTURE_OWNED_STOP" in text and drops is not None,text[-1000:]
    def packet_rows(lines):
        rows=[]
        for line in lines:
            m=re.match(r"(\d+(?:\.\d+)?)\s+IP\s+.*ICMP echo (?:request|reply), id (\d+), seq (\d+),",line)
            assert m is not None,("unparsed exact echo tuple",line)
            rows.append({"epoch_s":float(m[1]),"id":int(m[2]),"seq":int(m[3])})
        return rows
    request_rows,reply_rows=packet_rows(requests),packet_rows(replies)
    receipt={"scope":"server-owned wbdwl4 exact echo tuple","requests":len(requests),"replies":len(replies),
             "capture_kernel_drops":int(drops[1]),"owned_stop":True,"requests_raw":requests,"replies_raw":replies,
             "requests_parsed":request_rows,"replies_parsed":reply_rows}
    (out/("h3220-icmp-"+tag+".json")).write_text(json.dumps(receipt,indent=2)+"\n")
    assert receipt["capture_kernel_drops"]==0,receipt

def last_json(path):
    for line in reversed(path.read_text(errors="replace").splitlines()):
        if line.startswith("{"):return json.loads(line)
    raise AssertionError("missing measurement "+str(path))

def _run_mode(root,out,server_cmd,unix,ready,w,s,linux_app4):
    script=root/"tools"/"m0_h2955_wl_mixed.py"
    rows=[]
    mode=os.environ.get("WBD_WL_PUBLIC_MODE","")
    scenarios=["ramp"]+(["daily50","daily100","game-small"] if mode in ("normal","fixed","game4-fec") else [])
    directions=("up","down")
    if os.environ.get("WBD_H3208_WIN_PPS")=="1":
        scenarios=["pps64"]
        requested_direction=os.environ.get("WBD_H3208_WIN_DIRECTION","up")
        if requested_direction not in ("up","down","both"):
            raise ValueError("unsupported H3208 direction")
        directions=("up","down") if requested_direction=="both" else (requested_direction,)
        # No network activity in this preflight. Use the very same WSL path
        # and script as the actual child, deliberately without the host gate.
        # Fail before any business socket binds if either child cannot parse.
        expected=scenario_spec("pps64")
        probe=server_cmd("env","-u","WBD_H3208_WIN_PPS","python3","-u",unix(script),"--scenario-probe","pps64")
        payload=subprocess.check_output(probe,timeout=20,text=True,stderr=subprocess.STDOUT)
        observed=json.loads(next(line for line in reversed(payload.splitlines()) if line.startswith("{")))
        if observed!=expected:raise RuntimeError("H3210 host/WSL PPS scenario mismatch")
        (out/"h3210-pps-scenario-readback.json").write_text(json.dumps({"host":expected,"wsl_without_host_gate":observed},indent=2)+"\n")
        print("H3210_PPS_SCENARIO_READBACK "+json.dumps(observed,sort_keys=True),flush=True)
    unlimited=os.environ.get("WBD_H3245_UNLIMITED")=="1"
    if unlimited or os.environ.get("WBD_H3217_WEAK_UP")=="1":
        assert os.environ.get("GITHUB_ACTIONS")=="true" and (unlimited or mode=="fixed")
        if unlimited:
            scenarios=["weak-up-health"] if os.environ.get("H3274_HEALTH")=="1" else (["weak-up"] if os.environ.get("WBD_H3245_NO_PROBE")=="1" else ["weak-up","weak-up-pps"])
            directions=("up","down") if os.environ["H3245_ORDER"]=="up-first" else ("down","up")
            if os.environ.get("H3245_SINGLE_DIRECTION") in ("up","down"):directions=(os.environ["H3245_SINGLE_DIRECTION"],)
        else:scenarios=["weak-up-cap4" if os.environ.get("WBD_H3219_APP_CAP")=="1" else "weak-up"];directions=("up",)
        for scenario in scenarios:
            expected=scenario_spec(scenario)
            observed=json.loads(subprocess.check_output(server_cmd("python3","-u",unix(script),"--scenario-probe",scenario),timeout=20,text=True).splitlines()[-1])
            assert observed==expected
        route_script="$r=@(Find-NetRoute -RemoteIPAddress '10.66.0.1' | Where-Object {$_.DestinationPrefix}); $a=@(Get-NetIPAddress -AddressFamily IPv4 -InterfaceAlias 'WBDWLMAIN' | Where-Object {$_.IPAddress -eq '10.66.0.2'}); ConvertTo-Json -InputObject @{route=@($r | Select-Object InterfaceAlias,InterfaceIndex); source=@($a | Select-Object IPAddress,InterfaceIndex)} -Depth 3 -Compress"
        routes=json.loads(subprocess.check_output(["powershell.exe","-NoProfile","-NonInteractive","-Command",route_script],timeout=15,text=True))
        route,=routes["route"]; source,=routes["source"]
        assert route["InterfaceAlias"]=="WBDWLMAIN" and route["InterfaceIndex"]==source["InterfaceIndex"] and source["IPAddress"]=="10.66.0.2",routes
        (out/"h3217-ping-route.json").write_text(json.dumps(routes,indent=2))
        with capture_icmp(root,out,server_cmd,unix,ready,"idle"):
            idle=gateway_ping(12,time.monotonic()+.1,out/"h3217-idle-ping.json")
        assert idle["received"]>0,"tunnel gateway did not reply before load"
        # H3280 requires a real fresh post-GE calibrated low-demand base,
        # independent of clean-path RTT. Read actual bounded worker events;
        # no synthetic baseline input or product rate configuration.
        if unlimited and os.environ.get("WBD_H3274_SENTINEL_GATE")=="1":
            assert idle["received"]>=3,"post-GE independent idle ping qualification"
            clean=json.loads((out/"h3220-clean-ping.json").read_text())
            clean_end=max(x["end_epoch_s"] for x in clean["samples"])
            target=idle["p50_ms"]
            end=time.monotonic()+30
            base=None
            while time.monotonic()<end:
                log=(out/"client.log").read_text(errors="replace")
                events=re.findall(r"H3280_CALIBRATION_(READY|RESET) epoch=(\d+) wall_ms=(\d+)[^\r\n]*",log)
                ready_rows=re.findall(r"H3280_CALIBRATION_READY epoch=(\d+) wall_ms=(\d+) base_us=(\d+) samples=4 span_ms=(\d+)",log)
                if events and ready_rows and events[-1][0]=="READY":
                    e,wms,b,span=map(int,ready_rows[-1])
                    if e==int(events[-1][1]) and wms==int(events[-1][2]) and wms/1000>clean_end and abs(b/1000-target)<=max(30,target*.30) and span<=20000:
                        base={"epoch":e,"wall_ms":wms,"base_us":b,"samples":4,"span_ms":span,"clean_end_epoch_s":clean_end,"independent_idle_p50_ms":target,"independent_idle_received":idle["received"],"observed_before_bulk_epoch_s":time.time()}
                        break
                time.sleep(.5)
            assert base is not None,("fresh actual calibrated post-GE idle baseline unavailable",target,events[-4:])
            (out/"h3217-h3280-fresh-calibration.json").write_text(json.dumps(base,indent=2))
            print("H3280_FRESH_BASE "+json.dumps(base),flush=True)
    for scenario,direction in ((a,b) for a in scenarios for b in directions):
        setup(scenario)
        tag=direction if scenario=="ramp" else scenario+"-"+direction
        gate=out/("h2955-"+tag+".gate")
        gate.unlink(missing_ok=True)
        post_gates=[pathlib.Path(str(gate)+"."+side+"-post") for side in ("windows","linux")]
        for p in post_gates:p.unlink(missing_ok=True)
        token="H2955-"+tag+"-"+str(time.time_ns())
        lp=out/("h2955-"+tag+"-linux-app.log");wp=out/("h2955-"+tag+"-windows-app.log")
        short_enabled=os.environ.get("WBD_H3273_SHORT_TEST")=="1"
        short_origin=out/("h2955-"+tag+"-short-origin.log");short_client=out/("h2955-"+tag+"-short-client.log")
        with contextlib.ExitStack() as files:
            lf=files.enter_context(lp.open("w"));wf=files.enter_context(wp.open("w"))
            processes=[]
            try:
                linux=subprocess.Popen(server_cmd("python3","-u",unix(script),"linux",direction,linux_app4,"10.66.0.2",unix(gate),token,scenario),stdout=lf,stderr=subprocess.STDOUT)
                processes.append(linux);ready(lp,"H2947_SERVER_LISTEN",linux,30)
                win=subprocess.Popen([sys.executable,"-u",str(script),"windows",direction,"10.66.0.2",linux_app4,str(gate),token,scenario],stdout=wf,stderr=subprocess.STDOUT)
                processes.append(win)
                ready(lp,"H2947_LOAD_READY",linux,90 if scenario.startswith("weak-up") else 35);ready(wp,"H2947_LOAD_READY",win,90 if scenario.startswith("weak-up") else 35)
                shorts=[]
                if short_enabled:
                    assert scenario in ("weak-up","weak-up-health")
                    so=files.enter_context(short_origin.open("w"));sc=files.enter_context(short_client.open("w"))
                    origin=subprocess.Popen(server_cmd("python3","-u",unix(script),"--short-peer","origin",unix(gate),linux_app4,"10.66.0.2",token),stdout=so,stderr=subprocess.STDOUT)
                    processes.append(origin);shorts.append(origin);ready(short_origin,"SHORT_READY",origin,30)
                    client=subprocess.Popen([sys.executable,"-u",str(script),"--short-peer","client",str(gate),"10.66.0.2",linux_app4,token],stdout=sc,stderr=subprocess.STDOUT)
                    processes.append(client);shorts.append(client);ready(short_client,"SHORT_READY",client,30)
                if scenario.startswith("weak-up"):
                    cap_tag="load-"+tag if unlimited else "load"
                    ping_path=out/("h3217-load-ping-"+tag+".json" if unlimited else "h3217-load-ping.json")
                    with capture_icmp(root,out,server_cmd,unix,ready,cap_tag), sample_router_window(root,out,unix,ready,gate,tag if unlimited else ""), concurrent.futures.ThreadPoolExecutor(max_workers=1) as probe_pool:
                        gate.write_text(token)
                        ping=probe_pool.submit(gateway_ping,SECONDS,time.monotonic()+.25,ping_path)
                        assert win.wait(timeout=190)==0 and linux.wait(timeout=30)==0
                        ping.result()
                        for short in shorts:assert short.wait(timeout=65)==0,"short peer failed"
                else:
                    gate.write_text(token)
                    assert win.wait(timeout=190)==0 and linux.wait(timeout=30)==0
                assert w.poll() is None and s.poll() is None
            finally:
                for p in processes:
                    if p.poll() is None:p.kill();p.wait()
                gate.unlink(missing_ok=True)
                for p in post_gates:p.unlink(missing_ok=True)
        a,b=last_json(wp),last_json(lp)
        tx,rx=(a,b) if direction=="up" else (b,a)
        t,u=tx["tcp"],rx["tcp"]
        attempt={"direction":direction,"windows":a,"linux":b,"status":"UNQUALIFIED"}
        (out/("h2955-"+tag+"-attempt.json")).write_text(json.dumps(attempt,indent=2))
        if scenario.startswith("weak-up"):
            assert len(t["flows"])==len(u["flows"])==4
            assert [f["flow_id"] for f in t["flows"]]==[f["flow_id"] for f in u["flows"]]==list(range(4))
            for sf,rf in zip(t["flows"],u["flows"]):
                assert sf["sent"]>0 and sf["sent"]==rf["received"] and sf["tx_sha256"]==rf["rx_sha256"]
                assert sf["rx_end"]==rf["rx_end"]=="eof" and not sf["errors"] and not rf["errors"]
        assert t["sent"]==u["received"] and t["tx_sha256"]==u["rx_sha256"], ("TCP byte/hash mismatch",direction,t["sent"],u["received"])
        assert t["rx_end"]==u["rx_end"]=="eof" and not t["errors"] and not u["errors"], ("TCP EOF",direction,t["rx_end"],u["rx_end"],t["errors"],u["errors"])
        assert abs(a["start_epoch"]-b["start_epoch"])<2
        offered,received=tx["udp"],rx["udp"]
        assert received["received"]<=offered["sent"] and not received["bad"] and not received["outside"]
        assert len(u["rx_bytes_per_second"])==len(received["rx_unique_by_local_s"])==SECONDS
        phases=[]
        assert received["latency_sample_count"]>0
        for key in ("clock_offset_server_minus_windows_ns","clock_uncertainty_ns","post_clock_offset_ns","post_clock_uncertainty_ns"):
            assert a[key]==b[key]
        drift=abs(a["post_clock_offset_ns"]-a["clock_offset_server_minus_windows_ns"])
        bound=max(a["clock_uncertainty_ns"],drift+a["post_clock_uncertainty_ns"])/1e6
        all_samples=[v for group in received["sample_oneway_by_local_s"] for v in group]
        clock_valid=bool(all_samples) and bound<=5 and min(all_samples)>=-bound and drift<=a["clock_uncertainty_ns"]+a["post_clock_uncertainty_ns"]+1_000_000
        clock_status="ESTIMATED_WITH_BOUND" if clock_valid else "UNQUALIFIED_CLOCK_OR_NEGATIVE_SAMPLE"
        missing=offered["sent"]-received["received"]
        max_missing=max(received["first_seq"],received["max_internal_missing_run"],offered["sent"]-1-received["max_seq"])
        for name,lo,hi,target,burst in PHASES:
            span=hi-lo
            tcp=sum(u["rx_bytes_per_second"][lo:hi])*8/span/1e6
            udp=sum(received["rx_unique_by_local_s"][lo:hi])*SIZE*8/span/1e6
            offer=sum(offered["tx_bins"][lo:hi])*SIZE*8/span/1e6
            samples=sorted(v for group in received["sample_oneway_by_local_s"][lo:hi] for v in group)
            p99=samples[(99*len(samples)+99)//100-1] if samples else None
            phases.append({"burst":burst,"sample_oneway_p99_estimate_ms":p99 if clock_valid and p99 is not None and p99>=0 else None,"raw_sample_oneway_p99_ms":p99,"latency_samples":len(samples),"clock_status":clock_status,"clock_bound_ms":bound,"phase":name,"tcp_mbps":tcp,"udp_mbps":udp,"total_mbps":tcp+udp,"udp_offered_mbps":offer,"udp_target_mbps":target,"tcp_zero_seconds":sum(v==0 for v in u["rx_bytes_per_second"][lo:hi]),"offer_qualified":not target or offer>=.95*target})
        if scenario in ("pps64","weak-up-pps"):
            for phase in phases:
                phase["udp_target_pps"]=phase["udp_target_mbps"]*1_000_000/(8*SIZE)
                phase["udp_actual_offer_pps"]=phase["udp_offered_mbps"]*1_000_000/(8*SIZE)
                phase["udp_actual_receive_pps"]=phase["udp_mbps"]*1_000_000/(8*SIZE)
        rows.append({"scenario":scenario,"direction":direction,"udp_size":SIZE,"tcp_offer_mbps":TCP_RATE,"tcp_rx_window_bytes":sum(u["rx_bytes_per_second"]),"tcp_rx_tail_bytes":u["received"]-sum(u["rx_bytes_per_second"]),"clock_status":clock_status,"clock_bound_ms":bound,"phases":phases,"windows":a,"linux":b,"missing":missing,"max_missing_run":max_missing,"status":"MEASURED" if all(p["offer_qualified"] for p in phases) else "MEASURED_GENERATOR_LIMITED"})
        if unlimited:
            pg=json.loads((out/("h3217-load-ping-"+tag+".json")).read_text())
            cap=json.loads((out/("h3220-icmp-load-"+tag+".json")).read_text())
            req={(v["id"],v["seq"]) for v in cap["requests_parsed"]}
            rep={(v["id"],v["seq"]) for v in cap["replies_parsed"]}
            ok={(v["id"],v["seq"]) for v in pg["samples"] if v["rtt_ms"] is not None}
            probes={(v["id"],v["seq"]) for v in pg["samples"]}
            assert len(probes)==40
            extra_req,extra_rep=req-probes,rep-probes
            sentinel_enabled=os.environ.get("WBD_H3274_SENTINEL_GATE")=="1"
            if sentinel_enabled:
                log=(out/"client.log").read_text(errors="replace")
                ids=re.findall(r"H3280_SENTINEL_ID id=(\d+) exact_nonce_read=1",log)
                assert len(ids)==1 and int(ids[0])!=pg["echo_id"],("independent echo ID qualification",ids,pg["echo_id"])
                assert extra_req and extra_rep<=extra_req and all(i==int(ids[0]) for i,_ in extra_req|extra_rep),("unknown extra ICMP",extra_req,extra_rep)
            else:
                assert not extra_req and not extra_rep,("baseline unexpected additional echo",extra_req,extra_rep)
            req,rep=req&probes,rep&probes
            assert ok<=rep<=req<=probes,(ok,rep,req,probes)
            assert all(v["elapsed_s"]>=.900 for v in pg["samples"] if v["rtt_ms"] is None)
            tc=json.loads((out/("h3220-router-1hz-"+tag+".json")).read_text())["samples"]
            tw={}
            for side in ("up","down"):
                a0,b0=tc[0][side],tc[-1][side]
                tw[side]={k:b0[k]-a0[k] for k in ("bytes","packets","drops")}
                tw[side]["peak_qlen"]=max(z[side]["qlen"] for z in tc)
                assert tw[side]["packets"]>100 and tw[side]["peak_qlen"]<262144
            q=rows[-1]
            if short_enabled:
                q["short"]=short_report(short_origin,short_client,token)
                print("H3273_SHORT "+json.dumps({"direction":direction,**q["short"]}),flush=True)
            q.update(sentinel_echo={"enabled":sentinel_enabled,"request_count":len(extra_req),"reply_count":len(extra_rep),"ids":sorted({i for i,_ in extra_req|extra_rep}),"ordinary_benchmark_nonce_matched_by_raw_client":True},ping={k:v for k,v in pg.items() if k!="samples"},server_echo={"request":len(req),"reply":len(rep),"app":len(ok),"missing_before_server":len(probes-req),"missing_after_server":len(rep-ok)},window_router=tw)
            print("H3245_ARM "+json.dumps({"scenario":scenario,"direction":direction,"tcp_window_mbps":q["tcp_rx_window_bytes"]*8/SECONDS/1e6,"tail":q["tcp_rx_tail_bytes"],"udp_offer":offered["sent"],"udp_receive":received["received"],"udp_socket_drops":received.get("receiver_socket_drops"),"udp_p99_clock_status":clock_status,"phases":phases,"ping":q["ping"],"echo":q["server_echo"],"router":tw}),flush=True)
        (out/"h2955-mixed-result.json").write_text(json.dumps(rows,indent=2))
    return {"ramp":[r for r in rows if r["scenario"]=="ramp"],"practical":[r for r in rows if r["scenario"]!="ramp"]}

def run_mode(root,out,server_cmd,unix,ready,w,s,linux_app4):
    if os.environ.get("WBD_H3245_UNLIMITED")=="1":
        assert os.name=="nt" and os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("WBD_H3219_ROUTE_UP")=="1" and os.environ.get("WBD_H3220_WIRE_TEST")=="1"
        assert all(os.environ.get(k,"0") in ("","0") for k in ("WBD_H3220_UPLINK_WIRE_MBIT","WBD_H3225_UPLINK_WIRE_MBIT","WBD_H3227_UPLINK_WIRE_MBIT","WBD_H3233_GAME_UPLINK_WIRE_MBIT","WBD_H3219_APP_CAP"))
        from m0_outer_stress import impairment
        topo=json.loads((out/"h3219-topology.json").read_text())
        assert topo["namespace"]=="h228node" and topo["server_interface"]=="wan0"
        route_cmd="$r=@(Find-NetRoute -RemoteIPAddress '10.248.82.2' | Where-Object {$_.DestinationPrefix}); ConvertTo-Json -InputObject @($r|Select-Object DestinationPrefix,InterfaceIndex,NextHop) -Compress"
        routes=json.loads(subprocess.check_output(["powershell.exe","-NoProfile","-NonInteractive","-Command",route_cmd],text=True,timeout=15))
        if isinstance(routes,dict):routes=[routes]
        assert len(routes)==1 and routes[0]["DestinationPrefix"]=="10.248.82.2/32" and int(routes[0]["InterfaceIndex"])==int(os.environ["WBD_PLAN024_NATIVE_VERIFIED_IFINDEX"]) and routes[0]["NextHop"]==os.environ["WBD_W3_ROUTED_GATEWAY"],routes
        (out/"h3219-route-post-ready.json").write_text(json.dumps(routes,indent=2)+"\n")
        with capture_icmp(root,out,server_cmd,unix,ready,"clean"):
            ping=gateway_ping(6,time.monotonic()+.1,out/"h3220-clean-ping.json")
        cap=json.loads((out/"h3220-icmp-clean.json").read_text())
        expected={(p["id"],p["seq"]) for p in ping["samples"]}
        assert len(expected)==6 and ping["received"]==6 and expected<={(p["id"],p["seq"]) for p in cap["requests_parsed"]} and expected<={(p["id"],p["seq"]) for p in cap["replies_parsed"]},(ping,cap)
        mode=os.environ["WBD_WL_PUBLIC_MODE"]
        profile="h3245-unlimited-fixed" if mode in ("fixed","auto") or mode.endswith("-fec") else "h3245-unlimited-off"
        receipt={}
        try:
            with impairment(out,["wsl.exe","-d","Ubuntu","-u","root","--"],"l4router0","eth0",topo["host"],topo["endpoint"],profile_override=profile) as receipt:
                result=_run_mode(root,out,server_cmd,unix,ready,w,s,linux_app4)
            assert receipt["restored"] and all(v["packets"]>100 for v in receipt["observed"].values())
            if profile.endswith("-off"):assert all(v["drops"]==0 for v in receipt["observed"].values()),receipt
            else:assert all(v["drops"]>0 for v in receipt["observed"].values()),receipt
            return result
        finally:(out/"h3219-router-tc.json").write_text(json.dumps(receipt,indent=2)+"\n")
    if os.environ.get("WBD_H3220_WIRE_TEST")=="1":assert os.environ.get("WBD_H3217_WEAK_UP")=="1" and os.environ.get("WBD_H3219_ROUTE_UP")=="1"
    if os.environ.get("WBD_H3217_WEAK_UP")!="1":
        return _run_mode(root,out,server_cmd,unix,ready,w,s,linux_app4)
    assert os.name=="nt" and os.environ.get("GITHUB_ACTIONS")=="true"
    assert os.environ.get("WBD_WL_PUBLIC_MODE")=="fixed"
    if os.environ.get("WBD_H3219_ROUTE_UP")=="1":
        from m0_outer_stress import impairment
        topo=json.loads((out/"h3219-topology.json").read_text())
        assert topo["namespace"]=="h228node" and topo["server_interface"]=="wan0"
        route_cmd="$r=@(Find-NetRoute -RemoteIPAddress '10.248.82.2' | Where-Object {$_.DestinationPrefix}); ConvertTo-Json -InputObject @($r|Select-Object DestinationPrefix,InterfaceIndex,NextHop) -Compress"
        routes=json.loads(subprocess.check_output(["powershell.exe","-NoProfile","-NonInteractive","-Command",route_cmd],text=True,timeout=15))
        if isinstance(routes,dict):routes=[routes]
        assert len(routes)==1 and routes[0]["DestinationPrefix"]=="10.248.82.2/32" and int(routes[0]["InterfaceIndex"])==int(os.environ["WBD_PLAN024_NATIVE_VERIFIED_IFINDEX"]) and routes[0]["NextHop"]==os.environ["WBD_W3_ROUTED_GATEWAY"], routes
        (out/"h3219-route-post-ready.json").write_text(json.dumps(routes,indent=2)+"\n")
        wire_test=os.environ.get("WBD_H3220_WIRE_TEST")=="1"
        if wire_test:
            assert os.environ.get("WBD_H3219_APP_CAP","0")=="0" and os.environ.get("WBD_H3208_WIN_PPS","0")=="0"
            assert os.environ.get("WBD_H3220_UPLINK_WIRE_MBIT","0") in ("0","45")
            assert os.environ.get("WBD_H3225_UPLINK_WIRE_MBIT","0") in ("0","45")
            assert not (os.environ.get("WBD_H3220_UPLINK_WIRE_MBIT")=="45" and os.environ.get("WBD_H3225_UPLINK_WIRE_MBIT")=="45"),"do not combine wire budget experiments"
            ps="$r=@(Find-NetRoute -RemoteIPAddress '10.66.0.1' | Where-Object {$_.DestinationPrefix}); $a=@(Get-NetIPAddress -AddressFamily IPv4 -InterfaceAlias 'WBDWLMAIN' | Where-Object {$_.IPAddress -eq '10.66.0.2'}); ConvertTo-Json -InputObject @{route=@($r | Select-Object InterfaceAlias,InterfaceIndex); source=@($a | Select-Object IPAddress,InterfaceIndex)} -Depth 3 -Compress"
            clean_routes=json.loads(subprocess.check_output(["powershell.exe","-NoProfile","-NonInteractive","-Command",ps],timeout=15,text=True))
            route,=clean_routes["route"];source,=clean_routes["source"]
            assert route["InterfaceAlias"]=="WBDWLMAIN" and route["InterfaceIndex"]==source["InterfaceIndex"] and source["IPAddress"]=="10.66.0.2",clean_routes
            (out/"h3220-clean-route.json").write_text(json.dumps(clean_routes,indent=2)+"\n")
            with impairment(out,["wsl.exe","-d","Ubuntu","-u","root","--"],"l4router0","eth0",topo["host"],topo["endpoint"],profile_override="clean") as clean:
                assert all(all(h=="0:" for _,h in roots) for roots in clean["root_before"].values()),clean
                with capture_icmp(root,out,server_cmd,unix,ready,"clean"):
                    ping=gateway_ping(6,time.monotonic()+.1,out/"h3220-clean-ping.json")
                witness=json.loads((out/"h3220-icmp-clean.json").read_text())
                req={(r["id"],r["seq"]) for r in witness["requests_parsed"]}
                replies={(r["id"],r["seq"]) for r in witness["replies_parsed"]}
                expected={(r["id"],r["seq"]) for r in ping["samples"]}
                assert ping["received"]==6 and len(expected)==6 and expected<=req and expected<=replies,(ping,witness)
            (out/"h3220-clean-router.json").write_text(json.dumps(clean,indent=2)+"\n")
        receipt={}
        try:
            with impairment(out,["wsl.exe","-d","Ubuntu","-u","root","--"],"l4router0","eth0",topo["host"],topo["endpoint"],profile_override="h3220-up50-ge5" if wire_test else "h3219-up50-ge20") as receipt:
                result=_run_mode(root,out,server_cmd,unix,ready,w,s,linux_app4)
            assert receipt["restored"] and all(x["packets"]>100 for x in receipt["observed"].values())
            assert receipt["observed"]["up"]["drops"]>0
            if not wire_test:assert receipt["observed"]["down"]["drops"]>0
            assert receipt["observed"]["up"]["bytes"]>1000000
            return result
        finally:
            (out/"h3219-router-tc.json").write_text(json.dumps(receipt,indent=2)+"\n")
    profile="h3217-up50-ge20"
    ctl=lambda action:subprocess.run(["wsl.exe","-d","Ubuntu","-u","root","--","python3",
        unix(root/"tools"/"m0_wl_netem.py"),action,unix(out),profile],check=True,timeout=40)
    ctl("arm")
    try:
        return _run_mode(root,out,server_cmd,unix,ready,w,s,linux_app4)
    finally:
        try:ctl("snapshot")
        finally:ctl("cleanup")

if __name__=="__main__":
    if len(sys.argv)==3 and sys.argv[1]=="--scenario-probe":
        print(json.dumps(scenario_spec(sys.argv[2]),sort_keys=True),flush=True)
    else:
        if len(sys.argv)==3 and sys.argv[1]=="--icmp-witness":capture_icmp_child(sys.argv[2])
        elif len(sys.argv)==7 and sys.argv[1]=="--short-peer":short_peer(*sys.argv[2:])
        elif len(sys.argv)==4 and sys.argv[1]=="--tc-sample":sample_router_child(*sys.argv[2:])
        else:child(*sys.argv[1:])
