"""Actual Winsock/Linux TCP, independent sending/receiving; exact hash and bytes per flow."""
import hashlib,json,socket,sys,time,threading,os
BLOCK=bytes(range(256))*256
# Same business window; separate bounded TCP drain on both peers.
DRAIN_SECONDS=120 if os.environ.get("WBD_XDP_STRESS_PHASE") in ("carrier-abba","normal-tune","normal-efficiency","maximum-memory","pool-qualification") else 65
def pressure_next_due(previous,n,rate,accepted):
    # A late send doesn't bank multiple blocks for the measurement window.
    return max(previous+n/(rate*125000),accepted)

def exchange(sock,seconds,rate,send,receive,windows,*,app_pacing=False,on_window_start=None,long_tcp=False,paced_up100=False,paired_cpu100=False,pressure=False,paced_down80=False,paced_up80=False,app_gap_event=None):
    witness=pressure in ("witness80","witness180","witness52","witness70","witness96","held96","held180","held300")
    if pressure not in (False,True,"witness80","witness180","witness52","witness70","witness96","held96","held180","held300"):raise ValueError("unknown bounded window")
    if pressure in ("held96","held180","held300"):window=(10,seconds-5)
    elif pressure in ("witness180","witness52","witness70","witness96"):
        start_offset=int(os.environ["WBD_W3_WITNESS_OFFSET"])
        assert start_offset in ((38,28,54) if pressure=="witness96" else (40,60,80,105,130))
        window=(start_offset,start_offset+12)
    else:window=(4,16) if witness else (2,10)
    if pressure and ((seconds,rate)!=((300 if pressure=="held300" else 96 if pressure in ("witness96","held96") else 180 if pressure in ("witness180","held180") else 70 if pressure=="witness70" else 52 if pressure=="witness52" else 18,80) if witness else (12,100)) or send==receive or long_tcp):
        raise ValueError("not the exact scoped short pressure flow")
    if pressure=="held300" and (not app_pacing and not windows or (send,receive)!=((False,True) if windows else (True,False))):
        raise ValueError("held300 is a single app-paced Linux to Windows TCP flow")
    drain_seconds=120 if long_tcp or pressure=="held300" else DRAIN_SECONDS
    if paced_up100 and not paired_cpu100 and (not long_tcp or rate!=100 or ((send,receive)!=(True,False) if windows else (send,receive)!=(False,True))):
        raise ValueError("paced TCP300 requires the 100 Mbps application uplink fixture")
    if paired_cpu100 and (not paced_up100 or not long_tcp or rate!=100 or send==receive):
        raise ValueError("paired CPU requires one application-paced 100 Mbps TCP300 flow")
    if paced_down80 and (not long_tcp or (seconds,rate)!=(300,80) or pressure or paced_up100 or paired_cpu100
            or (send,receive)!=((False,True) if windows else (True,False))):
        raise ValueError("stock 80 Mbps fixture requires one Linux to Windows TCP300 flow")
    if paced_up80 and (not long_tcp or (seconds,rate)!=(300,80) or pressure or paced_up100 or paired_cpu100 or paced_down80
            or (send,receive)!=((True,False) if windows else (False,True))):
        raise ValueError("UP probe requires one Windows to Linux application-paced TCP300 flow")
    paced80=paced_down80 or paced_up80
    if long_tcp and (seconds!=300 or (rate and not (paced_up100 or paced80)) or send==receive):
        raise ValueError("long TCP instrumentation requires one scoped 300s direction")
    app_pacing=windows or app_pacing or paired_cpu100 or paced80
    sock.settimeout(.5)
    result={"sent":0,"received":0,"tx_sha256":"","rx_sha256":"","tx_end":"inactive","rx_end":"inactive","steady_rx_bytes":0,"max_rx_gap_s":0}
    result["socket_sndbuf"]=sock.getsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF)
    result["socket_rcvbuf"]=sock.getsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF)
    result["send_timeouts"]=0
    if pressure:result.update(pressure_window_s=list(window),pressure_tx_bytes=0,pressure_rx_bytes=0)
    if pressure in ("witness70","witness96","held96","held180","held300") and send:result["accepted_tx_per_second"]=[0]*seconds
    if (paced_up100 or paced80) and send:result.update(paced_app_target_mbps=rate,paced_app_accepted_window_bytes=0)
    result["drain_budget_s"]=drain_seconds
    result["last_rx_elapsed_s"]=None
    result["rx_eof_elapsed_s"]=None
    result["rx_after_business_bytes"]=0
    result["tx_shutdown_elapsed_s"]=None
    if os.environ.get("WBD_W3_WEAK_MATRIX")=="1" or (long_tcp and receive):
        result["rx_bytes_per_second"]=[0]*int(__import__("math").ceil(seconds))
        result["first_rx_elapsed_s"]=None
    clock=time.monotonic
    clock_receipt=None
    up_diag=paced_up80 and windows and send and os.environ.get("WBD_M0_UP_APP_PACER_DIAG")=="1"
    up_clock=os.environ.get("WBD_M0_UP_APP_PACER_CLOCK") if paced_up80 and windows and send else None
    if up_clock is not None:
        if not up_diag or on_window_start is not None or os.name!="nt":
            raise ValueError("UP pacing clock trial requires one local Windows sender and no foreign window clock")
        from m0_win_up_app_pacer_diag import select_clock
        clock,clock_receipt=select_clock(up_clock)
    start=clock();errors=[]
    rotation=not long_tcp and os.environ.get("WBD_W3_ROTATION_STRESS")=="1"
    result.update(window_start_unix=time.time(),window_seconds=seconds)
    if witness:result["witness_clock_ns"]=[int(start*1e9),int(result["window_start_unix"]*1e9)]
    if paired_cpu100:
        result.update(clock_monotonic_ns=int(start*1e9),cpu100_app_pacer="CUMULATIVE_PYTHON_64K")
        if send:result["steady_accepted_bytes"]=0
    if on_window_start is not None:on_window_start(start)
    if pressure=="held300" and windows:
        print("WBD_HELD300_RECEIVER_WINDOW_STARTED seconds=300 target_app_mbps=80",flush=True)
    if paced_down80 and windows:print("WBD_STOCK80_RECEIVER_WINDOW_STARTED seconds=300 target_app_mbps=80",flush=True)
    if paced_up80:
        result["up_probe_role"]="windows_sender" if windows else "linux_receiver"
        if windows:print("WBD_UP_PROBE300_SENDER_WINDOW_STARTED seconds=300 target_app_mbps=80",flush=True)
    if rotation:result.update(max_full_window_rx_gap_s=0.0,rx_gaps_ge_1s=0,rx_gaps_ge_3s=0,rx_gaps_ge_10s=0)
    def tx():
        h=hashlib.sha256()
        app_diag=None
        try:
            if up_diag:
                from m0_win_up_app_pacer_diag import AppPacer
                app_diag=AppPacer(start,seconds,rate)
            if not app_pacing and send and rate:
                import struct
                sock.setsockopt(socket.SOL_SOCKET,47,struct.pack("=Q",int(rate*125000)))
            deadline=start+seconds
            pressure_due=start
            if send:
                while clock()<deadline:
                    if app_pacing and rate:
                        due=pressure_due if (pressure or paced80) else start+result["sent"]/(rate*125000)
                        remaining=due-clock()
                        if remaining>0:time.sleep(min(remaining,.02));continue
                    if app_diag is not None:entered=clock()
                    try:n=sock.send(BLOCK)
                    except socket.timeout:
                        if app_diag is not None:app_diag.record(due,entered,clock(),None,0,len(BLOCK))
                        result["send_timeouts"]+=1;continue
                    if app_diag is not None:returned=clock()
                    if not n:raise RuntimeError("send returned zero")
                    result["sent"]+=n;h.update(BLOCK[:n])
                    if pressure:
                        accepted=clock()
                        pressure_due=pressure_next_due(pressure_due,n,rate,accepted)
                        if window[0]<=accepted-start<window[1]:result["pressure_tx_bytes"]+=n
                        if pressure in ("witness70","witness96","held96","held180","held300") and 0<=accepted-start<seconds:result["accepted_tx_per_second"][int(accepted-start)]+=n
                    if paced_up100 or paced80:
                        accepted=clock()
                        if paced80:pressure_due=pressure_next_due(pressure_due,n,rate,accepted)
                        if accepted<deadline:result["paced_app_accepted_window_bytes"]+=n
                        if paired_cpu100 and start+10<=accepted<deadline-5:result["steady_accepted_bytes"]+=n
                        if app_diag is not None:app_diag.record(due,entered,returned,accepted,n,len(BLOCK))
                result["tx_end"]="deadline"
            if not send:
                while result["rx_end"]=="inactive" and clock()<start+seconds+drain_seconds:time.sleep(.02)
            sock.shutdown(socket.SHUT_WR)
            result["tx_shutdown_elapsed_s"]=clock()-start
        except Exception as e:errors.append("tx:"+repr(e));result["tx_end"]="error"
        finally:
            result["tx_sha256"]=h.hexdigest()
            if app_diag is not None:
                timing=app_diag.summary()
                if clock_receipt is not None:timing["clock"]=clock_receipt
                result["up_app_pacer_diag"]=timing
    def rx():
        h=hashlib.sha256();buf=bytearray(262144);last=start;last_in_window=start
        app_gap=None
        if app_gap_event is not None:
            assert windows and receive and not send and pressure=="held300"
            from m0_down_app_gap import GapPulse
            app_gap=GapPulse(start,app_gap_event.set,app_gap_event.reset)
        measure_window=on_window_start is not None and receive
        long_receive=(long_tcp or witness) and receive
        if long_receive:
            long_last=0.0
            result.update(max_full_window_rx_gap_s=0.0,max_steady_window_rx_gap_s=0.0,
                          rx_gaps_ge_200ms=0,rx_gap_episodes_ge_200ms=[])
            for secs in (1,5,10,30,57):result[f"rx_gaps_ge_{secs}s"]=0
            if paced80:result["rx_steady_long_gap_counts"]={"5":0,"10":0}
            def long_gap(until,resume_bytes=None):
                nonlocal long_last
                end=min(until,seconds)
                full=max(0.,end-long_last)
                between=window if witness else (10,seconds-5)
                steady=max(0.,min(until,between[1])-max(long_last,between[0]))
                result["max_full_window_rx_gap_s"]=max(result["max_full_window_rx_gap_s"],full)
                result["max_steady_window_rx_gap_s"]=max(result["max_steady_window_rx_gap_s"],steady)
                if full>=.2:
                    result["rx_gaps_ge_200ms"]+=1
                    if not paced80 or full>=5:
                        result["rx_gap_episodes_ge_200ms"].append({
                            "start_s":long_last,"end_s":end,"duration_s":full,
                            "steady_clipped_duration_s":steady,"resume_bytes":resume_bytes,
                            "end_censored":resume_bytes is None})
                    if paced80:
                        for secs in (5,10):result["rx_steady_long_gap_counts"][str(secs)]+=int(steady>=secs)
                    for secs in (1,5,10,30,57):result[f"rx_gaps_ge_{secs}s"]+=int(full>=secs)
                long_last=end
        if measure_window:
            rx_bins=[0]*seconds
            last_business_rx=start
            business_gap=0.0
        try:
            while clock()<start+seconds+drain_seconds:
                try:n=sock.recv_into(buf)
                except socket.timeout:
                    if app_gap is not None:app_gap.timeout(clock())
                    continue
                now=clock()
                if not n:
                    result["rx_end"]="eof";result["rx_eof_elapsed_s"]=now-start;return
                if app_gap is not None:app_gap.receive(now)
                if measure_window and now<start+seconds:
                    rx_bins[int(now-start)]+=n
                    business_gap=max(business_gap,now-last_business_rx)
                    last_business_rx=now
                if long_receive and now<start+seconds:long_gap(now-start,n)
                if "rx_bytes_per_second" in result:
                    if result["first_rx_elapsed_s"] is None:result["first_rx_elapsed_s"]=now-start
                    second=int(now-start)
                    if second<seconds:result["rx_bytes_per_second"][second]+=n
                if rotation and now<start+seconds:
                    gap=now-last_in_window
                    last_in_window=now
                    result["max_full_window_rx_gap_s"]=max(result["max_full_window_rx_gap_s"],gap)
                    for threshold in (1,3,10):result[f"rx_gaps_ge_{threshold}s"]+=int(gap>=threshold)
                result["last_rx_elapsed_s"]=now-start
                if now-start>=seconds:result["rx_after_business_bytes"]+=n
                if pressure and window[0]<=now-start<window[1]:result["pressure_rx_bytes"]+=n
                result["received"]+=n;h.update(memoryview(buf)[:n])
                if 10<=now-start<seconds-5:
                    result["steady_rx_bytes"]+=n
                    result["max_rx_gap_s"]=max(result["max_rx_gap_s"],now-last)
                last=now
            result["rx_end"]="timeout"
        except Exception as e:errors.append("rx:"+repr(e));result["rx_end"]="error"
        finally:
            if app_gap is not None:result["app_gap_pulse"]=app_gap.finish()
            if long_receive:long_gap(seconds)
            if measure_window:
                result["mixed_tcp_rx_window_bins"]=rx_bins
                result["mixed_tcp_max_no_rx_s"]=max(business_gap,start+seconds-last_business_rx)
            if rotation:
                # Include initial and final silence in the actual six-minute business window.
                gap=max(0,seconds-(last_in_window-start))
                result["max_full_window_rx_gap_s"]=max(result["max_full_window_rx_gap_s"],gap)
                for threshold in (1,3,10):result[f"rx_gaps_ge_{threshold}s"]+=int(gap>=threshold)
            result["rx_sha256"]=h.hexdigest()
    t=threading.Thread(target=tx);r=threading.Thread(target=rx);t.start();r.start()
    # Join both against the SAME absolute deadline. A completed TX thread
    # must not shorten the RX drain to five seconds after the business window.
    join_deadline=start+seconds+drain_seconds+2
    for worker in (t,r):
        worker.join(max(0,join_deadline-clock()))
    if t.is_alive() or r.is_alive():
        errors.append("exchange thread timeout")
        try:sock.shutdown(socket.SHUT_RDWR)
        except OSError:pass
        sock.close()
        for worker in (t,r):worker.join(3)
    result["errors"]=errors
    return result
def active(direction,windows):
    return ((direction!="down" if windows else direction!="up"),(direction!="up" if windows else direction!="down"))
def summarize(rows,seconds):
    return {"flows":rows,"bytes":sum(x["sent"]+x["received"] for x in rows),"sent":sum(x["sent"] for x in rows),"received":sum(x["received"] for x in rows),"rx_mbps":sum(x["steady_rx_bytes"] for x in rows)*8/(seconds-15)/1e6,"end":"eof" if all(x["rx_end"]=="eof" and x["tx_end"] in ("deadline","inactive") and not x["errors"] for x in rows) else "incomplete"}
def serve(host,port,seconds,rate,direction,streams):
    rows=[None]*streams;threads=[]
    with socket.socket() as l:
        l.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);l.bind((host,port));l.listen(streams);l.settimeout(100)
        print("SOURCE_READY",flush=True)
        def work(sock):
            with sock:
                sock.settimeout(40)
                i=int(sock.recv(1)[0]);assert 0<=i<streams
                sock.sendall(b"R")
                rows[i]=exchange(sock,seconds,rate/streams,*active(direction,False),False)
        for _ in range(streams):
            s,_=l.accept();t=threading.Thread(target=work,args=(s,));t.start();threads.append(t)
        for t in threads:t.join(seconds+DRAIN_SECONDS+35)
    assert all(x is not None for x in rows),rows
    out=summarize(rows,seconds)
    out["end"]="deadline" if out["end"]=="eof" else out["end"]
    print(json.dumps(out),flush=True)
def client(host,port,local,seconds,case,connected):
    n=case["streams"];rows=[None]*n;threads=[];socks=[]
    try:
        for i in range(n):
            sock=socket.socket()
            sock.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,case["rcvbuf"])
            if case.get("sndbuf"):sock.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,case["sndbuf"])
            sock.settimeout(35);sock.bind((local,0));sock.connect((host,port));socks.append(sock)
        if connected:connected()
        def work(i,sock):
            with sock:
                sock.sendall(bytes([i]));assert sock.recv(1)==b"R"
                rows[i]=exchange(sock,seconds,case["rate"]/n,*active(case["direction"],True),True)
        for i,sock in enumerate(socks):
            t=threading.Thread(target=work,args=(i,sock));t.start();threads.append(t)
        for t in threads:t.join(seconds+DRAIN_SECONDS+35)
        assert all(x is not None for x in rows),rows
        return summarize(rows,seconds)
    finally:
        for s in socks:s.close()
if __name__=="__main__":
    serve(sys.argv[1],int(sys.argv[2]),int(sys.argv[3]),int(sys.argv[4]),sys.argv[5],int(sys.argv[6]))
