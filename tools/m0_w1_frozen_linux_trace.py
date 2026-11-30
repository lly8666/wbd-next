#!/usr/bin/env python3
"""Frozen x86 Linux client/server on the same Windows runner's WSL kernel.
Diagnostic only: same workload and impairment; distinct Linux veth path.
"""
import hashlib,json,os,pathlib,re,subprocess,sys,time,tempfile,shutil
import m0_dual_rust_tcp_local as h
O=h.O
TRACE=os.environ.get("WBD_W1_TRACE","1")=="1"
LOSS=int(os.environ.get("WBD_W1_LOSS","1"))
EDT=os.environ.get("WBD_W1_EDT","default")
SECONDS=int(os.environ.get("WBD_W1_SECONDS","40"))
JITTER=int(os.environ.get("WBD_W1_JITTER","0"))
MTU=int(os.environ.get("WBD_W1_MTU","1460"))
assert LOSS in (0,1,3,5) and EDT in ("default","off") and SECONDS in (40,180) and JITTER in (0,20) and MTU in (1160,1460)
ROOT=pathlib.Path(os.environ.get("WBD_W1_BUNDLE","linux-dual-tcp-bundle")).resolve()
CAPTURE=os.environ.get("WBD_W1_CAPTURE")=="1"
SOURCE="f3cbdccc9b66d3df109d0374fa2be85946b873ea"
m=json.loads((ROOT/"manifest.json").read_text())
assert m["source_sha"]==SOURCE and m["architecture"]=="x86_64"
for name in ("wbd-v4-client","wbd-v4-server","libwbd_engine.so"):
    assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest()==m["sha256"][name]
row={"status":"INCOMPLETE","source_sha":SOURCE,"fixture_sha":os.environ["GITHUB_SHA"],"duration":SECONDS,
     "loss_pct":LOSS,"edt":EDT,"delay_ms_each":200,"jitter_ms":JITTER,"outer_mtu":MTU,"offer_mbps":250,"scope":"native Linux TUN/RAW and independent veth/netem topology", "kernel":os.uname().release,"trace_enabled":TRACE,"capture_enabled":CAPTURE,"bundle_path":str(ROOT),"output_path":str(O)}
server=client=origin=None
captures=[]
def clock_anchor():
    before=time.monotonic_ns();real=time.time_ns();after=time.monotonic_ns()
    return {"mono_before_ns":before,"real_ns":real,"mono_after_ns":after}
def finish_captures():
    for proc,path in captures:
        if proc.poll() is None:
            proc.send_signal(__import__("signal").SIGINT)
            proc.wait(timeout=10)
        if proc.returncode!=0:raise RuntimeError(f"tcpdump exit {proc.returncode}: {path}")
        (path.with_suffix(".txt")).write_text(h.run("tcpdump","-nn","-tt","-S","-r",path))
    captures.clear()
target="198.18.77.2"
port=5400
# Real Linux inode permissions, not DrvFS chmod emulation.
secrets=pathlib.Path(tempfile.mkdtemp(prefix='wbd-w1-',dir='/tmp'))
try:
    h.make()
    h.ns(h.T,"sysctl","-qw","net.ipv4.tcp_congestion_control=cubic")
    h.ns(h.T,"tc","qdisc","replace","dev","app0","root","fq")
    for ns in (h.C,h.S):h.ns(ns,"tc","qdisc","replace","dev","wan0","root","fq")
    # Kernel underlay latency before product starts, same physical veths.
    if os.environ.get("WBD_W1_PATH_DIAG")=="1":
        (O/"ping-clean.txt").write_text(h.ns(h.C,"ping","-n","-c","8","-i","0.2","-W","2","10.248.82.2"))
    (secrets/"route-key.hex").write_text(hashlib.sha256(("W1-TRACE-"+os.environ["GITHUB_RUN_ID"]).encode()).hexdigest()+"\n")
    (secrets/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
    h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",str(secrets/"key.pem"),"-out",str(secrets/"cert.pem"),"-subj","/CN=wbd-h2228.example.test","-addext","subjectAltName=DNS:wbd-h2228.example.test")
    for name in ("route-key.hex","users.json","key.pem"):(secrets/name).chmod(0o600)
    common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",secrets/"route-key.hex","--mode","normal","--outer-repair","on","--outer-mtu",str(MTU)]
    env=["env","WBD_M0_ACK_PROBE=2","WBD_M0_TRACE_RETRANS="+str(int(TRACE)),"LD_LIBRARY_PATH="+str(ROOT)]
    if EDT=="off":env.append("WBD_M0_NATIVE_EDT=0")
    server=h.spawn(h.S,O/"server.log",*env,ROOT/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",secrets/"users.json","--lease-pool","10.66.0.128/25","--tls-cert",secrets/"cert.pem","--tls-key",secrets/"key.pem",*common)
    h.until(server,lambda:"V4_PUBLIC_MULTI_SERVER_READY role=server port=443" in (O/"server.log").read_text())
    client=h.spawn(h.C,O/"client.log",*env,ROOT/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.248.81.2","--local-port","44100","--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0","--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",secrets/"install",*common)
    h.until(client,lambda:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in (O/"client.log").read_text())
    assert "WBD_DUAL_RUST_TCP_OWNER_START" in (O/"client.log").read_text()
    h.ns(h.C,"ip","route","replace",target+"/32","dev","wbdc0")
    local=json.loads(h.ns(h.C,"ip","-j","-4","addr","show","dev","wbdc0"))[0]["addr_info"][0]["local"]
    app=pathlib.Path("tools/m0_winxdp_pressure_tcp.py").resolve()
    origin=h.spawn(h.T,O/"origin.log",sys.executable,app,target,port,SECONDS,250,"down",1)
    h.until(origin,lambda:"SOURCE_READY" in (O/"origin.log").read_text())
    for dev in ("rc0","rs0"):
        args=["tc","qdisc","replace","dev",dev,"root","netem","delay","200ms"]
        if JITTER:args.extend([str(JITTER)+"ms","distribution","normal"])
        h.ns(h.R,*args,"loss",str(LOSS)+"%","limit","32768")
    actual={dev:h.ns(h.R,"tc","-s","qdisc","show","dev",dev) for dev in ("rc0","rs0")}
    h.save(O/"actual-netem-readback.json",actual)
    assert all("200ms" in v and (not JITTER or str(JITTER)+"ms" in v) and (not LOSS or f"loss {LOSS}%" in v) for v in actual.values())
    if os.environ.get("WBD_W1_PATH_DIAG")=="1":
        # A direct IP echo bypasses the business TCP and the outer WBD carrier.
        (O/"ping-shaped.txt").write_text(h.ns(h.C,"ping","-n","-c","12","-i","0.2","-W","3","10.248.82.2"))
        h.save(O/"endpoint-fq.json",{ns:json.loads(h.ns(ns,"tc","-s","-j","qdisc","show","dev","wan0")) for ns in (h.C,h.S)})
    h.save(O/"qdisc-before.json",{dev:json.loads(h.ns(h.R,"tc","-s","-j","qdisc","show","dev",dev)) for dev in ("rc0","rs0")})
    if CAPTURE:
        h.save(O/"clock-start.json",clock_anchor())
        for ns,role in ((h.S,"server"),(h.C,"client")):
            path=O/(role+"-outer.pcap")
            proc=h.spawn(ns,O/(role+"-capture.log"),"tcpdump","-p","-n","-i","wan0","-s","54","-B","4096","-c","20000","-w",path,"tcp and port 443")
            captures.append((proc,path))
            h.until(proc,lambda role=role:"listening on" in (O/(role+"-capture.log")).read_text())
    # Invoke the exact same benchmark client function on native Linux.
    code="import json,sys;sys.path.insert(0,sys.argv[1]);from m0_winxdp_pressure_tcp import client;print(json.dumps(client(sys.argv[2],5400,sys.argv[3],int(sys.argv[4]),dict(streams=1,rcvbuf=67108864,sndbuf=16777216,rate=250,direction='down'),None)))"
    raw=h.ns(h.C,sys.executable,"-c",code,str(app.parent),target,local,str(SECONDS))
    received=json.loads(raw);h.save(O/"app-client.json",received)
    origin.wait(timeout=25)
    sent=json.loads((O/"origin.log").read_text().splitlines()[-1])
    h.save(O/"qdisc-after.json",{dev:json.loads(h.ns(h.R,"tc","-s","-j","qdisc","show","dev",dev)) for dev in ("rc0","rs0")})
    if CAPTURE:
        h.save(O/"clock-end.json",clock_anchor())
        finish_captures()
    h.stop(client);h.stop(server)
    cl=(O/"client.log").read_text(errors="replace");sl=(O/"server.log").read_text(errors="replace")
    stop=client.returncode==server.returncode==0 and all("WBD_DUAL_RUST_TCP_OWNER_STOP" in x and "V4_PUBLIC_SHARED_TUN_STOP" in x for x in (cl,sl))
    exact=received["end"]=="eof" and sent["end"]=="deadline" and received["received"]==sent["sent"]>0 and received["flows"][0]["rx_sha256"]==sent["flows"][0]["tx_sha256"] and received["flows"][0]["rx_end"]==sent["flows"][0]["rx_end"]=="eof"
    row.update(edt_receipts={"client":[x for x in cl.splitlines() if x.startswith("WBD_M0_TCP_EDT ")],"server":[x for x in sl.splitlines() if x.startswith("WBD_M0_TCP_EDT ")]},received=received,sent=sent,exact=exact,stop=stop,trace={"client":sum("event=ack_emit" in x for x in cl.splitlines()),"server":sum("event=ack_input" in x for x in sl.splitlines()),"rate_samples":sum("WBD_M0_RATE_SAMPLE " in x for x in sl.splitlines())})
    if exact and stop:row["status"]="MEASURED_EXACT"
except Exception as e:
    row["error"]=repr(e)
finally:
    if captures:
        try:finish_captures()
        except Exception as e:row["capture_error"]=repr(e)
    for proc in (origin,client,server):
        if proc and proc.poll() is None:
            try:h.stop(proc)
            except Exception as e:row["cleanup_error"]=repr(e)
    shutil.rmtree(secrets)
    for ns in reversed(h.N):subprocess.run(["ip","netns","del",ns],check=False)
    h.save(O/"result.json",row);print("W1_FROZEN_LINUX_TRACE "+json.dumps(row),flush=True)
if row["status"]!="MEASURED_EXACT":raise SystemExit(2)
