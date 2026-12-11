"""CI-only exact app-socket admission stages; 20s active, no product changes."""
import ast,os,pathlib

assert os.environ.get("GITHUB_ACTIONS")=="true"
assert os.environ.get("WBD_W3_ORIGINAL_SOCKET_STAGE")=="1"
assert os.environ.get("WBD_W3_ORIGINAL_COVER_LIVE")=="2"

def one(s,a,b):
    assert s.count(a)==1,("M0_SOCKET_STAGE_ANCHOR",a[:115],s.count(a))
    return s.replace(a,b)

w=pathlib.Path("tools/m0_w2_direct_batch.py")
s=w.read_text(encoding="utf-8")
def rw(a,b):
    global s
    s=one(s,a,b)

rw('PORT=5402; UPORT=5403; SECONDS=CALIBRATION_SECONDS if',
   'SOCKET_STAGE_SHORT=os.environ.get("WBD_W3_ORIGINAL_SOCKET_SHORT")=="1"\n'
   'SOCKET_STAGE_MARK=os.environ.get("WBD_W3_ORIGINAL_SOCKET_STAGE")=="1"\n'
   'if SOCKET_STAGE_MARK:assert RETRY_ORIG_COVER==2 and RETRY_UNLIMITED_DOWN and MODE=="fixed" and ROUTED_L4\n'
   'PORT=5402; UPORT=5403; SECONDS=20 if SOCKET_STAGE_SHORT else CALIBRATION_SECONDS if')
rw('        "WBD_W3_ORIGINAL_COVER_LIVE="+str(RETRY_ORIG_COVER),\n',
   '        "WBD_W3_ORIGINAL_COVER_LIVE="+str(RETRY_ORIG_COVER),\n'
   '        "WBD_W3_ORIGINAL_SOCKET_SHORT="+str(int(SOCKET_STAGE_SHORT)),\n')
rw('"WBD_M0_RETRY_NATIVE_AB="+str(int(RETRY_AB)) ,"WBD_M0_RETRY_UNLIMITED_DOWN="+str(int(RETRY_UNLIMITED_DOWN)),sys.executable',
   '"WBD_M0_RETRY_NATIVE_AB="+str(int(RETRY_AB)) ,"WBD_M0_RETRY_UNLIMITED_DOWN="+str(int(RETRY_UNLIMITED_DOWN)),'
   '"WBD_W3_ORIGINAL_SOCKET_SHORT="+str(int(SOCKET_STAGE_SHORT)),"WBD_W3_ORIGINAL_COVER_LIVE="+str(RETRY_ORIG_COVER),sys.executable')

rw('        assert SECONDS==300 and ROUTED_NORMAL_TCP300 and ROUTED_L4 and MODE=="fixed" and WEAK_LOSS==WEAK_JITTER==20',
   '        assert SECONDS==(20 if SOCKET_STAGE_SHORT else 300) and ROUTED_NORMAL_TCP300 and ROUTED_L4 and MODE=="fixed" and WEAK_LOSS==WEAK_JITTER==20')
rw('        assert SAT_DIRECTION in ("up","down") and SECONDS==(CALIBRATION_SECONDS if SHORT_GE0 else 300)',
   '        assert SAT_DIRECTION in ("up","down") and SECONDS==(20 if SOCKET_STAGE_SHORT else CALIBRATION_SECONDS if SHORT_GE0 else 300)')
rw(' seconds=300 rate_cap=none cover_ack=',
   ' seconds="+str(SECONDS)+" rate_cap=none cover_ack=')

rw('''def dial(host,local,source_port=0):
    s=socket.socket();s.settimeout(35);s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,67108864);s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,16777216)
    s.bind((local,source_port));s.connect((host,PORT));return s''',
'''def app_socket_stage(stage,call,*args):
    # Never print the exception, endpoint, headers or address.
    try:result=call(*args)
    except OSError as e:
        if SOCKET_STAGE_MARK and os.name=="nt":
            code=getattr(e,"winerror",None)
            if isinstance(code,int):print(f"WBD_M0_APP_SOCKET_STAGE outcome=ERROR op={stage} winerror={code}",flush=True)
        raise
    if SOCKET_STAGE_MARK and os.name=="nt" and stage in ("BIND","CONNECT","START_SEND","START_RECV"):
        print(f"WBD_M0_APP_SOCKET_STAGE outcome=OK op={stage}",flush=True)
    return result

def dial(host,local,source_port=0):
    s=app_socket_stage("CREATE",socket.socket)
    app_socket_stage("SET_TIMEOUT",s.settimeout,35)
    app_socket_stage("SET_RCVBUF",s.setsockopt,socket.SOL_SOCKET,socket.SO_RCVBUF,67108864)
    app_socket_stage("SET_SNDBUF",s.setsockopt,socket.SOL_SOCKET,socket.SO_SNDBUF,16777216)
    app_socket_stage("BIND",s.bind,(local,source_port))
    app_socket_stage("CONNECT",s.connect,(host,PORT))
    return s''')
rw('            observed=(sockets[0].getsockname(),sockets[0].getpeername())',
   '            observed=(app_socket_stage("LOCAL_NAME",sockets[0].getsockname),app_socket_stage("PEER_NAME",sockets[0].getpeername))')
rw('                s.sendall(b"L"+bytes([i]));assert recv(s,1)==b"R"',
   '                app_socket_stage("START_SEND",s.sendall,b"L"+bytes([i]));assert app_socket_stage("START_RECV",recv,s,1)==b"R"')
# Keep same hash, EOF, FEC, actual L4/W1Q and normal Stop acceptance.
# Only shorten the offered-load window and label it as admission evidence.
rw('==300 and tx["tx_end"]=="deadline"','==SECONDS and tx["tx_end"]=="deadline"')
rw('and tx["tx_shutdown_elapsed_s"]>=299.99','and tx["tx_shutdown_elapsed_s"]>=SECONDS-.01')
rw('assert len(rx["rx_bytes_per_second"])==300','assert len(rx["rx_bytes_per_second"])==SECONDS')
rw('start=rx["window_start_unix"];end=start+300','start=rx["window_start_unix"];end=start+SECONDS')
rw('"app_accepted_window_mbps":accepted*8/300/1e6','"app_accepted_window_mbps":accepted*8/SECONDS/1e6')
rw('        "window_seconds_each":300,"drain_budget_s":120,',
   '        "window_seconds_each":SECONDS,"drain_budget_s":120,"scope_is_short_admission":SOCKET_STAGE_SHORT,')
rw('"window_goodput_mbps":8*sum(bins)/300/1e6,"steady_goodput_mbps":8*sum(bins[10:295])/285/1e6,',
   '"window_goodput_mbps":8*sum(bins)/SECONDS/1e6,"steady_goodput_mbps":8*sum(bins[10:SECONDS-5])/(SECONDS-15)/1e6,')
ast.parse(s);w.write_bytes(s.encode("utf-8"))

p=pathlib.Path("tools/m0_winxdp_pressure_tcp.py")
s=p.read_text(encoding="utf-8")
rw('    if retry_unlimited_down and (rate or seconds!=300 or not long_tcp or pressure or paced80 or paced_up100 or paired_cpu100 or',
   '    socket_stage_short=retry_unlimited_down and os.environ.get("WBD_W3_ORIGINAL_SOCKET_SHORT")=="1"\n'
   '    socket_stage_mark=retry_unlimited_down and os.environ.get("WBD_W3_ORIGINAL_SOCKET_STAGE")=="1"\n'
   '    expected_window=20 if socket_stage_short else 300\n'
   '    if retry_unlimited_down and (rate or seconds!=expected_window or not long_tcp or pressure or paced80 or paced_up100 or paired_cpu100 or')
rw('if long_tcp and (seconds!=300 or (rate and not (paced_up100 or paced80)) or send==receive):',
   'if long_tcp and (seconds!=expected_window or (rate and not (paced_up100 or paced80)) or send==receive):')
rw('    sock.settimeout(.5)\n',
   '    try:sock.settimeout(.5)\n'
   '    except OSError as e:\n'
   '        if socket_stage_mark and windows and getattr(e,"winerror",None)==10013:\n'
   '            print("WBD_M0_APP_SOCKET_STAGE outcome=ERROR op=DATA_SET_TIMEOUT winerror=10013",flush=True)\n'
   '        raise\n')
rw('                    continue\n                now=clock()\n                if not n:',
   '                    continue\n'
   '                except OSError as e:\n'
   '                    if socket_stage_mark and windows and getattr(e,"winerror",None)==10013:\n'
   '                        print("WBD_M0_APP_SOCKET_STAGE outcome=ERROR op=DATA_RECV_INTO winerror=10013",flush=True)\n'
   '                    raise\n'
   '                now=clock()\n                if not n:')
ast.parse(s);p.write_bytes(s.encode("utf-8"))
print("WBD_M0_APP_SOCKET_STAGE_REPLAY_PASS seconds="+("20" if os.environ.get("WBD_W3_ORIGINAL_SOCKET_SHORT")=="1" else "300"))
