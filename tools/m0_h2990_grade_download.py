#!/usr/bin/env python3
"""Actual one-flow uncapped Linux->Windows TCP, 60s and separate drain."""
import json,os,socket,subprocess,sys
from m0_winxdp_pressure_tcp import exchange
SECONDS=60
PORT=45902
def work(sock,win):
    sock.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,64*1024*1024)
    sock.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,16*1024*1024)
    sock.settimeout(40)
    if win:
        sock.sendall(b"L");assert sock.recv(1)==b"R"
    else:
        assert sock.recv(1)==b"L";sock.sendall(b"R")
    return exchange(sock,SECONDS,0,not win,win,win,on_window_start=lambda _:None)
def peer(role,host,local=None):
    if role=="server":
        with socket.socket() as l:
            l.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
            l.bind((host,PORT));l.listen(1);l.settimeout(45)
            print("H2990_LISTEN",flush=True)
            with l.accept()[0] as s:row=work(s,False)
    else:
        with socket.socket() as s:
            s.settimeout(40);s.bind((local,0));s.connect((host,PORT))
            row=work(s,True)
    print(json.dumps(row),flush=True)
    assert row["rx_end"]=="eof" and not row["errors"],row
def run_mode(root,out,server_cmd,unix,ready,w,s,linux_app4):
    script=root/"tools"/"m0_h2990_grade_download.py"
    def routed(action,*args):
        x=subprocess.check_output(["wsl.exe","-d","Ubuntu","-u","root","--","python3","-u",unix(root/"tools"/"m0_w3_wsl_l4_path.py"),action,*args],text=True,timeout=30)
        return json.loads(x) if x.strip() else None
    lp=out/"h2990-linux-app.log";wp=out/"h2990-windows-app.log"
    ps=[]
    with lp.open("w") as lf,wp.open("w") as wf:
        try:
            linux=subprocess.Popen(server_cmd("python3","-u",unix(script),"server",linux_app4),stdout=lf,stderr=subprocess.STDOUT)
            ps.append(linux);ready(lp,"H2990_LISTEN",linux,30)
            shape=routed("shape-ge5",os.environ["WBD_PLAN024_NATIVE_VERIFIED_HOST_IP4"])
            before=routed("snapshot")
            win=subprocess.Popen([sys.executable,"-u",str(script),"client",linux_app4,"10.66.0.2"],stdout=wf,stderr=subprocess.STDOUT)
            ps.append(win)
            wr=win.wait(timeout=170);lr=linux.wait(timeout=25)
            after=routed("snapshot")
            assert wr==lr==0 and w.poll() is None and s.poll() is None,(wr,lr)
        finally:
            routed("clear")
            for p in ps:
                if p.poll() is None:p.kill();p.wait()
    tx=json.loads(lp.read_text().splitlines()[-1]);rx=json.loads(wp.read_text().splitlines()[-1])
    bins=rx["mixed_tcp_rx_window_bins"]
    assert len(bins)==SECONDS and tx["sent"]==rx["received"] and tx["tx_sha256"]==rx["rx_sha256"] and tx["tx_end"]=="deadline" and tx["rx_end"]==rx["rx_end"]=="eof" and not tx["errors"] and not rx["errors"],(tx,rx)
    row={"group":os.environ["H2990_GROUP"],"grade":os.environ["H2990_GRADE"],"source":os.environ["WIN_PRODUCT_SOURCE"],"seconds":SECONDS,"streams":1,"direction":"down","offered_rate_limit_mbps":0,
         "actual_business_bytes_60s":sum(bins),"download_mbps_60s":sum(bins)*8/60/1e6,"steady_mbps_10_55s":sum(bins[10:55])*8/45/1e6,"per_second_bytes":bins,
         "zero_receive_seconds":sum(n==0 for n in bins),"max_no_rx_s":rx["mixed_tcp_max_no_rx_s"],"total_delivered_bytes_with_drain":rx["received"],"after_window_bytes":rx["rx_after_business_bytes"],
         "tx_sha256":tx["tx_sha256"],"rx_sha256":rx["rx_sha256"],"exact_eof":True,"shape":shape,"qdisc_before":before,"qdisc_after":after,"tx":tx,"rx":rx,
         "scope":"same hosted Windows WinXDP/Wintun to Linux WSL x86_64, real routed GE5/RTT400, one app flow, no background UDP or application pace"}
    (out/"h2990-download.json").write_text(json.dumps(row,indent=2)+"\n")
    print("H2990_DOWNLOAD "+json.dumps({k:v for k,v in row.items() if k not in ("shape","qdisc_before","qdisc_after","tx","rx")}),flush=True)
    return row
if __name__=="__main__":peer(*sys.argv[1:])
