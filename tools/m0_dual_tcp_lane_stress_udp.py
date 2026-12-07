#!/usr/bin/env python3
"""Six-minute numbered real UDP echo workload; no retransmit/reconnect."""
import collections,contextlib,json,os,signal,socket,struct,sys,threading,time,math

PPS=int(os.environ.get("WBD_W3_STRESS_UDP_PPS","625"))
SIZE=int(os.environ.get("WBD_W3_STRESS_UDP_SIZE","1000"))
BODY=b"x"*(SIZE-8)
TRACE=os.environ.get("WBD_W3_ARCH_TRACE")=="1"
UP_PROBE=os.environ.get("WBD_W3_ARCH_UP_PROBE")=="1"
def ranges(values):
    out=[]
    for i in sorted(values):
        if out and i==out[-1][1]+1:out[-1][1]=i
        else:out.append([i,i])
    return out
def expand(r):
    return {i for a,b in r for i in range(a,b+1)}
def timing(times,start,seconds):
    inside=sorted(t for t in times if start<=t<start+seconds)
    gap_edges=list(zip([start]+inside,inside+[start+seconds]))
    gaps=[b-a for a,b in gap_edges]
    longest=max(gap_edges,key=lambda ab:ab[1]-ab[0])
    bins=[0]*seconds
    for t in inside:bins[int(t-start)]+=1
    return {"first_s":inside[0]-start if inside else None,"last_s":inside[-1]-start if inside else None,
            "max_gap_s":max(gaps,default=float(seconds)),"max_gap_start_s":longest[0]-start,"max_gap_end_s":longest[1]-start,"gaps_ge_1s":sum(g>=1 for g in gaps),
            "gaps_ge_3s":sum(g>=3 for g in gaps),"gaps_ge_10s":sum(g>=10 for g in gaps),
            "rx_per_second":bins}
@contextlib.contextmanager
def paced_wait():
    # The Windows hosted Python sleep previously delivered only ~128pps
    # instead of 625pps. Own one high-resolution fixture timer; no spin,
    # no product timing changes, no silent fallback.
    if sys.platform!="win32":
        yield time.sleep
        return
    import ctypes
    from ctypes import wintypes
    k=ctypes.WinDLL("kernel32",use_last_error=True)
    k.CreateWaitableTimerExW.argtypes=[ctypes.c_void_p,ctypes.c_wchar_p,wintypes.DWORD,wintypes.DWORD]
    k.CreateWaitableTimerExW.restype=wintypes.HANDLE
    k.SetWaitableTimer.argtypes=[wintypes.HANDLE,ctypes.POINTER(ctypes.c_longlong),wintypes.LONG,ctypes.c_void_p,ctypes.c_void_p,wintypes.BOOL]
    k.SetWaitableTimer.restype=wintypes.BOOL
    k.WaitForSingleObject.argtypes=[wintypes.HANDLE,wintypes.DWORD]
    k.WaitForSingleObject.restype=wintypes.DWORD
    k.CloseHandle.argtypes=[wintypes.HANDLE]
    k.CloseHandle.restype=wintypes.BOOL
    timer=k.CreateWaitableTimerExW(None,None,2,0x100002)
    if not timer:raise ctypes.WinError(ctypes.get_last_error())
    def wait(seconds):
        due=ctypes.c_longlong(-max(1,math.ceil(seconds*10000000)))
        if not k.SetWaitableTimer(timer,ctypes.byref(due),0,None,None,False):
            raise ctypes.WinError(ctypes.get_last_error())
        if k.WaitForSingleObject(timer,1000)!=0:raise RuntimeError("fixture UDP high-resolution timer did not signal")
    try:yield wait
    finally:k.CloseHandle(timer)
def client(host,local,port,seconds):
    sent={};received={};duplicates=0;bad=0;errors=collections.Counter();end=threading.Event()
    start=time.perf_counter();wall=time.time()
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s,paced_wait() as wait:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,1024*1024)
        s.bind((local,0));s.connect((host,port));s.settimeout(.1)
        addr=s.getsockname()
        def rx():
            nonlocal duplicates,bad
            while not end.is_set():
                try:packet=s.recv(2048)
                except socket.timeout:continue
                except OSError as e:errors["rx:"+repr(e)]+=1;time.sleep(.01);continue
                now=time.perf_counter()
                if len(packet)!=SIZE or packet[8:]!=BODY:bad+=1;continue
                seq=struct.unpack_from("!Q",packet)[0]
                if seq in received:duplicates+=1
                else:received[seq]=now
        worker=threading.Thread(target=rx);worker.start()
        due=start;seq=0
        try:
            while True:
                now=time.perf_counter()
                if now>=start+seconds:break
                if now<due:wait(due-now);continue
                at=time.perf_counter()
                try:
                    if s.send(struct.pack("!Q",seq)+BODY)==SIZE:sent[seq]=at
                    else:errors["short UDP send"]+=1
                except OSError as e:errors["tx:"+repr(e)]+=1
                seq+=1
                # Absolute grid, skip missed slots; no catch-up burst.
                due+=1/PPS
                now=time.perf_counter()
                if due<=now:due+=(int((now-due)*PPS)+1)/PPS
            time.sleep(3)
        finally:end.set();worker.join()
    valid=set(sent)&set(received);rtt=sorted((received[i]-sent[i])*1000 for i in valid)
    def quantile(q):return rtt[min(len(rtt)-1,int(q*(len(rtt)-1)))] if rtt else None
    windows=[]
    for a in range(0,seconds,30):
        ids={i for i,at in sent.items() if a<=at-start<a+30}
        windows.append({"start_s":a,"sent":len(ids),"echoed":len(ids&valid),"missing":len(ids-valid)})
    return {"kind":"udp-client","host":host,"local":addr,"window_start_unix":wall,"seconds":seconds,
            "actual_elapsed_s":time.perf_counter()-start,"target_mbps":PPS*SIZE*8/1e6,
            "attempted":seq,"sent":len(sent),"received":len(valid),"missing":len(sent)-len(valid),
            "sent_ranges":ranges(sent),"received_ranges":ranges(received),"outside":len(set(received)-set(sent)),
            "bad":bad,"duplicates":duplicates,"errors":dict(errors),"loss_pct":100*(len(sent)-len(valid))/len(sent) if sent else None,
            "actual_offer_mbps":len(sent)*SIZE*8/seconds/1e6,
            "offer_qualified":.95*PPS*seconds<=len(sent)<=1.05*PPS*seconds,
            "pacer":"high-resolution-waitable-timer" if sys.platform=="win32" else "high-resolution-perf-counter-sleep",
            "clock":vars(time.get_clock_info("perf_counter")),"rtt_ms":{str(q):quantile(q) for q in (.5,.95,.99)},
            "trace_samples": [{"seq":i,"send_unix":wall+sent[i]-start,"receive_unix":wall+received[i]-start if i in received else None,"rtt_ms":(received[i]-sent[i])*1000 if i in received else None} for i in sorted(sent) if i%128==0] if TRACE else [],
            "probe_send_clock": [[i,wall+at-start] for i,at in sent.items()] if UP_PROBE else [],
            "probe_return_clock": [[i,wall+at-start] for i,at in received.items()] if UP_PROBE else [],
            "probe_clock_drift_s":time.time()-(wall+time.perf_counter()-start) if UP_PROBE else None,
            "windows":windows,"tx_per_second":timing(list(sent.values()),start,seconds)["rx_per_second"],**timing(list(received.values()),start,seconds)}
def origin(host,port):
    stop=False
    def done(*_):
        nonlocal stop
        stop=True
    signal.signal(signal.SIGTERM,done)
    seen={};echoed=set();echo_times={};duplicates=0;bad=0;errors=collections.Counter();peers=set();samples={}
    clock_start=time.perf_counter();wall_start=time.time()
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,1024*1024);s.bind((host,port));s.settimeout(.1)
        print("UDP_READY",flush=True)
        while not stop:
            try:packet,peer=s.recvfrom(2048)
            except socket.timeout:continue
            except OSError as e:errors["rx:"+repr(e)]+=1;continue
            now=time.perf_counter()
            if len(packet)!=SIZE or packet[8:]!=BODY:bad+=1;continue
            seq=struct.unpack_from("!Q",packet)[0];peers.add(peer)
            if seq in seen:duplicates+=1
            else:seen[seq]=now
            try:
                if s.sendto(packet,peer)==SIZE:
                    echoed.add(seq)
                    if UP_PROBE:echo_times[seq]=time.perf_counter()
                    if TRACE and seq%128==0:samples[seq]={"seq":seq,"receive_unix":wall_start+now-clock_start,"echo_submit_unix":wall_start+time.perf_counter()-clock_start}
                else:errors["short UDP echo"]+=1
            except OSError as e:errors["tx:"+repr(e)]+=1
    ordered=sorted(seen.items(),key=lambda row:row[1]);times=[v for _,v in ordered];gaps=[b-a for a,b in zip(times,times[1:])]
    longest=max(range(len(gaps)),key=gaps.__getitem__) if gaps else None
    gap_receipt=None if longest is None else {"before_seq":ordered[longest][0],"after_seq":ordered[longest+1][0],"before_unix":wall_start+times[longest]-clock_start,"after_unix":wall_start+times[longest+1]-clock_start}
    return {"kind":"udp","host":host,"count":len(seen),"echoed":len(echoed),"seen_ranges":ranges(seen),
            "echoed_ranges":ranges(echoed),"peers":sorted(peers),"duplicates":duplicates,"bad":bad,
            "errors":dict(errors),"trace_samples":list(samples.values()),"max_internal_gap_s":max(gaps,default=None),"max_internal_gap_receipt":gap_receipt,
            "gaps_ge_1s":sum(g>=1 for g in gaps),"gaps_ge_3s":sum(g>=3 for g in gaps),"gaps_ge_10s":sum(g>=10 for g in gaps),
            "probe_receive_clock": [[i,wall_start+at-clock_start] for i,at in seen.items()] if UP_PROBE else [],
            "probe_echo_clock": [[i,wall_start+at-clock_start] for i,at in echo_times.items()] if UP_PROBE else [],
            "probe_clock_drift_s":time.time()-(wall_start+time.perf_counter()-clock_start) if UP_PROBE else None,
            "receive_span_s":times[-1]-times[0] if times else 0}
def pair(c,s):
    sent=expand(c["sent_ranges"]);seen=expand(s["seen_ranges"]);echo=expand(s["echoed_ranges"]);rx=expand(c["received_ranges"])
    return {"up_missing":len(sent-seen),"origin_echo_failed":len(seen-echo),"down_missing":len(echo-rx),
            "roundtrip_missing":len(sent-rx),
            "up_loss_pct":100*len(sent-seen)/len(sent) if sent else None,
            "down_loss_pct_conditional":100*len(echo-rx)/len(echo) if echo else None,
            "roundtrip_loss_pct":100*len(sent-rx)/len(sent) if sent else None,
            "unexpected_at_origin":len(seen-sent),"unexpected_at_client":len(rx-echo),
            "exact_sequence_accounting":seen<=sent and echo<=seen and rx<=echo and
                len(sent)==c["sent"] and len(seen)==s["count"] and len(echo)==s["echoed"] and len(rx)==c["received"],
            "same_origin_socket":len(s["peers"])==1}
if __name__=="__main__":
    if sys.argv[1:]==["pacer-check"]:
        start=time.perf_counter();due=start;n=0
        with paced_wait() as wait:
            while time.perf_counter()-start<2:
                now=time.perf_counter()
                if now<due:wait(due-now);continue
                n+=1;due+=1/PPS
                now=time.perf_counter()
                if due<=now:due+=(int((now-due)*PPS)+1)/PPS
        print(json.dumps({"clock":vars(time.get_clock_info("perf_counter")),"monotonic":vars(time.get_clock_info("monotonic")),"sent_slots":n,"expected":PPS*2}),flush=True)
        assert .95*PPS*2<=n<=1.05*PPS*2,"fixture pacing preflight outside 5%"
        raise SystemExit(0)
    role,host,port=sys.argv[1],sys.argv[2],int(sys.argv[3])
    result=origin(host,port) if role=="origin" else client(host,sys.argv[4],port,int(sys.argv[5]))
    print(json.dumps(result),flush=True)
