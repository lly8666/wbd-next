"""H3164 synthetic gated TCP peers. Vary only source write quantum and launch phase."""
import hashlib,json,os,pathlib,socket,threading,time
from m0_udp_up_capacity import await_load_gate
def run_peer(role,host,port,seconds,rate,flows,profile):
    assert profile in ("same64","phase64","same16") and rate>0 and flows in (2,8)
    write_size=16384 if profile=="same16" else 65536
    block=bytes(range(256))*(write_size//256)
    index=(port-5402)//10
    assert 0<=index<flows and 5402+10*index==port
    phase_ns=int(index*write_size/(rate*125000)*1e9/flows) if profile=="phase64" else 0
    sender=role=="origin"
    def work(sock):
        with sock:
            sock.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,67108864)
            sock.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,16777216)
            sock.settimeout(40)
            if sender: assert sock.recv(1)==b"L";sock.sendall(b"R")
            else: sock.sendall(b"L");assert sock.recv(1)==b"R"
            await_load_gate()
            gate_ns=int(pathlib.Path(os.environ["WBD_M0_FIXTURE_LOAD_GO"]).read_text())
            stop_ns=gate_ns+seconds*1_000_000_000
            pause=(gate_ns-time.monotonic_ns())/1e9
            if pause>0:time.sleep(pause)
            sock.settimeout(.5)
            result={"sent":0,"received":0,"tx_sha256":"","rx_sha256":"","tx_end":"inactive","rx_end":"inactive",
                    "native_gate_ns":gate_ns,"phase_ns":phase_ns,"write_size":write_size,"profile":profile,
                    "rx_bytes_per_second":[0]*seconds,"send_timeouts":0,"short_writes":0,"tail_accepted":0,
                    "accepted_5ms_bytes":[0]*(seconds*200),"accepted_5ms_calls":[0]*(seconds*200)}
            errors=[];rx_done=threading.Event()
            def tx():
                h=hashlib.sha256()
                try:
                    if sender:
                        while time.monotonic_ns()<stop_ns:
                            due=gate_ns+phase_ns+int(result["sent"]*1e9/(rate*125000))
                            remaining=(due-time.monotonic_ns())/1e9
                            if remaining>0:time.sleep(min(remaining,.02));continue
                            try:n=sock.send(block)
                            except socket.timeout:result["send_timeouts"]+=1;continue
                            if not n:raise RuntimeError("send returned zero")
                            accepted=time.monotonic_ns()
                            result["sent"]+=n;h.update(block[:n]);result["short_writes"]+=int(n<write_size)
                            k=(accepted-gate_ns)//5_000_000
                            if 0<=k<len(result["accepted_5ms_bytes"]):
                                result["accepted_5ms_bytes"][k]+=n;result["accepted_5ms_calls"][k]+=1
                            else:result["tail_accepted"]+=n
                        result["tx_end"]="deadline"
                    else:rx_done.wait(seconds+70)
                    sock.shutdown(socket.SHUT_WR)
                except Exception as ex:errors.append("tx:"+repr(ex));result["tx_end"]="error"
                finally:result["tx_sha256"]=h.hexdigest()
            def rx():
                h=hashlib.sha256();buf=bytearray(262144);last=gate_ns;max_gap=0
                try:
                    until=stop_ns+65_000_000_000
                    while time.monotonic_ns()<until:
                        try:n=sock.recv_into(buf)
                        except socket.timeout:continue
                        now=time.monotonic_ns()
                        if not n:result["rx_end"]="eof";break
                        result["received"]+=n;h.update(memoryview(buf)[:n])
                        k=(now-gate_ns)//1_000_000_000
                        if 0<=k<seconds:
                            result["rx_bytes_per_second"][k]+=n
                            max_gap=max(max_gap,now-last);last=now
                    else:result["rx_end"]="timeout"
                except Exception as ex:errors.append("rx:"+repr(ex));result["rx_end"]="error"
                finally:
                    result["rx_sha256"]=h.hexdigest();result["mixed_tcp_max_no_rx_s"]=max(max_gap,stop_ns-last)/1e9
                    rx_done.set()
            t=threading.Thread(target=tx);r=threading.Thread(target=rx);t.start();r.start()
            end=stop_ns+70_000_000_000
            for w in (t,r):w.join(max(0,(end-time.monotonic_ns())/1e9))
            if t.is_alive() or r.is_alive():
                errors.append("exchange timeout")
                try:sock.shutdown(socket.SHUT_RDWR)
                except OSError:pass
                for w in (t,r):w.join(3)
            result["errors"]=errors
            if not sender:
                result.pop("accepted_5ms_bytes");result.pop("accepted_5ms_calls")
            print(json.dumps(result,separators=(",",":")),flush=True)
            assert result["rx_end"]=="eof" and not errors
    if sender:
        with socket.socket() as listener:
            listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
            listener.bind((host,port));listener.listen(1);listener.settimeout(90)
            print("SOURCE_READY",flush=True);work(listener.accept()[0])
    else:work(socket.create_connection((host,port),timeout=40))
