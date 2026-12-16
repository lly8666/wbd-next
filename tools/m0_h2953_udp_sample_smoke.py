import pathlib,sys,socket,threading,time
sys.path.insert(0,"tools")
import m0_udp_up_capacity as u
u.SIZE=128;u.PADDING=b"U"*120;u.BURST=1
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as a, socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as b:
    a.bind(("127.0.0.1",0));b.bind(("127.0.0.1",0));a.connect(b.getsockname());b.connect(a.getsockname())
    a.settimeout(2);b.settimeout(.1)
    start=time.monotonic()+.1
    result={}
    t=threading.Thread(target=lambda:result.update(u.receive_bound(b,"127.0.0.1",count_limit=1000,routed_window=(start,1,1024000,1),sample_stride=16)))
    t.start();time.sleep(max(0,start-time.monotonic()))
    sent=u.send_connected(a,"127.0.0.1",seconds=1,rate_bps=1024000,second_bins=True,sample_stride=16)
    t.join(4)
    assert not t.is_alive() and sent["sent"]==result["received"]==1000 and result["latency_sample_count"]>0 and result["max_internal_missing_run"]==0,(sent,result)
print("H2953 sampled UDP loopback receipt OK")
