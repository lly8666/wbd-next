#!/usr/bin/env python3
"""One unpaced TCP download, same native ARM runner and topology, A/B.
A and B are full matching endpoint pairs from independently verified bundles.
"""
import hashlib,json,os,pathlib,re,subprocess,sys,time
import m0_dual_tcp_lane_smoke as h

O=h.O
LOSS=int(os.environ["WBD_QOS_WEAK_LOSS"])
DURATION=120
TARGET="198.18.77.2"
PORT=5300
ORDER=os.environ["WBD_QOS_WEAK_ORDER"]
assert LOSS in (0,1,3,5) and ORDER in ("AB","BA")
SOURCES={"A":"6d2bd41de08a883651c93287986257d238c29e90","B":"dfba5aecdbe0259ed723fb0b610dd015f9c4d231"}
BUNDLES={k:pathlib.Path(os.environ["WBD_QOS_"+k+"_BUNDLE"]).resolve() for k in SOURCES}
APP=pathlib.Path("tools/m0_dual_tcp_long_app.py").resolve()
def ns(n,*args):return h.ns(n,*args)
def save(p,v):h.save(p,v)
def qdisc():
    return {dev:json.loads(ns(h.R,"tc","-s","-j","qdisc","show","dev",dev)) for dev in ("rc0","rs0")}
def impair():
    commands={}
    # Exact stationary loss equation from m0_dual_tcp_weak_relay.py.
    # 0% fixed delay control, all nonzero loss profiles correlated jitter.
    for dev,jitter in (("rc0",15),("rs0",10)):
        subprocess.run(["ip","netns","exec",h.R,"tc","qdisc","del","dev",dev,"root"],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        terms=["delay","200ms"]
        if LOSS:
            terms += [str(jitter)+"ms","50%","distribution","paretonormal"]
            bad=(LOSS/100-.001)/(.9-.001)
            p=.25*bad/(1-bad)
            terms += ["loss","gemodel",str(round(p*100,6))+"%","25%","90%","0.1%"]
        else:terms += ["loss","random","0%"]
        args=["tc","qdisc","replace","dev",dev,"root","handle","1:","netem",*terms,"limit","65536"]
        ns(h.R,*args)
        ns(h.R,"tc","qdisc","replace","dev",dev,"parent","1:1","handle","10:","pfifo","limit","65536")
        commands[dev]=args
    return commands

def case(k):
    d=O/k;d.mkdir()
    bundle=BUNDLES[k]
    row={"variant":k,"source_sha":SOURCES[k],"harness_sha":os.environ["GITHUB_SHA"],"loss_target_pct_each_direction":LOSS,
         "added_rtt_ms":400,"source_seconds":DURATION,"outer_mtu":1460,"mode":"normal","fec":"off",
         "scheduler":"flow-fair" if k=="B" else "pre-QoS","priority":"normal","rotation":"off","application_offer":"unpaced","status":"INCOMPLETE"}
    server=client=origin=app=None
    try:
        h.shape(False)
        # No origin cap, and identical fq discipline on the two endpoint WANs.
        # h.make() installed fq maxrate 50mbit. Replacing the same kind
        # can preserve unspecified attributes; destroy and create a fresh fq.
        row["origin_qdisc_before_reset"]=ns(h.T,"tc","-s","qdisc","show","dev","app0")
        ns(h.T,"tc","qdisc","del","dev","app0","root")
        ns(h.T,"tc","qdisc","add","dev","app0","root","fq")
        row["origin_qdisc_after_reset"]=ns(h.T,"tc","-s","qdisc","show","dev","app0")
        assert "qdisc fq " in row["origin_qdisc_after_reset"] and not re.search(r"\bmaxrate\b",row["origin_qdisc_after_reset"]),row["origin_qdisc_after_reset"]
        for endpoint in (h.C,h.S):ns(endpoint,"tc","qdisc","replace","dev","wan0","root","fq")
        common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",O/"route-key.hex","--mode","normal","--outer-mtu","1460"]
        env=["env","LD_LIBRARY_PATH="+str(bundle)]
        server=h.spawn(h.S,d/"server.log",*env,bundle/"wbd-v4-server",
            "--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24",
            "--users-file",O/"users.json","--lease-pool","10.66.0.128/25","--tls-cert",O/"cert.pem","--tls-key",O/"key.pem",*common)
        h.until(server,lambda:"V4_PUBLIC_MULTI_SERVER_READY role=server port=443" in server.fixture_log.read_text())
        client=h.spawn(h.C,d/"client.log",*env,bundle/"wbd-v4-client",
            "--raw-interface","wan0","--local-ip","10.248.81.2","--local-port","44100","--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0",
            "--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",d/"install","--rotation-interval","0s",*common,
            *(["--client-priority","normal","--packet-scheduler","flow-fair"] if k=="B" else []))
        h.until(client,lambda:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in client.fixture_log.read_text())
        h.until(server,lambda:"WBD_DUAL_RUST_TCP_OWNER_START" in server.fixture_log.read_text())
        assert "WBD_DUAL_RUST_TCP_OWNER_START" in client.fixture_log.read_text()
        if k=="B":
            for p,side in ((client,"false"),(server,"true")):
                assert "WBD_CLIENT_QOS_APPLIED server="+side+" priority=0 small=false" in p.fixture_log.read_text()
        ns(h.C,"ip","route","replace",TARGET+"/32","dev","wbdc0")
        row["mtu_readback"]={role:json.loads(ns(n,"ip","-j","link","show","dev",dev))[0]["mtu"] for role,n,dev in (("client",h.C,"wbdc0"),("server",h.S,"wbds0"))}
        assert set(row["mtu_readback"].values())=={1389},row["mtu_readback"]
        origin=h.spawn(h.T,d/"origin.json",sys.executable,APP,"origin",str(PORT),TARGET,str(DURATION))
        h.until(origin,lambda:f":{PORT} " in ns(h.T,"ss","-ltn"))
        row["netem_commands"]=impair()
        before=qdisc();save(d/"qdisc-before.json",before)
        cpu={role:h.cpu_seconds(p) for role,p in (("client",client),("server",server))}
        start=time.monotonic()
        app=h.spawn(h.C,d/"client.json",sys.executable,APP,"client",str(PORT),TARGET,str(DURATION))
        # Do not call an incomplete stream zero throughput. Preserve each leg.
        try:app.wait(timeout=240)
        except subprocess.TimeoutExpired:row["application_timeout"]=True
        if app.poll() is not None:
            try:origin.wait(timeout=45)
            except subprocess.TimeoutExpired:row["origin_timeout"]=True
        row["app_wall_seconds"]=time.monotonic()-start
        row["returncodes"]={"client_app":app.poll(),"origin":origin.poll()}
        row["product_cpu_s"]={role:h.cpu_seconds(p)-cpu[role] for role,p in (("client",client),("server",server)) if p.poll() is None}
        after=qdisc();save(d/"qdisc-after.json",after)
        row["observed_loss"]={}
        for dev in after:
            a=next(q for q in before[dev] if q["kind"]=="netem");b=next(q for q in after[dev] if q["kind"]=="netem")
            emitted=b["packets"]-a["packets"];dropped=b["drops"]-a["drops"]
            row["observed_loss"][dev]={"emitted":emitted,"dropped":dropped,"pct":100*dropped/(emitted+dropped) if emitted+dropped else None}
        if app.returncode==0 and origin.returncode==0:
            rx=json.loads(app.fixture_log.read_text());tx=json.loads(origin.fixture_log.read_text())
            row.update(received=rx,sent=tx)
            exact=rx["eof"] and rx["received_bytes"]==tx["sent_bytes"]>0 and rx["sha256"]==tx["sha256"] and tx["seconds"]>=DURATION
            row["hash_exact"]=exact
            if exact:
                row["download_mbps"]=rx["mbps"]
                row["first_120s_mbps"]=rx["first_120s_mbps"]
                row["cpu_s_per_gib"]={role:v/(rx["received_bytes"]/1024**3) for role,v in row["product_cpu_s"].items()}
                row["status"]="MEASURED_EXACT"
        # Stop after taking performance snapshots, not inside the measured interval.
        for proc in (app,origin,client,server):h.stop(proc)
        row["product_exit"]={"client":client.returncode,"server":server.returncode}
        row["owner_stop"]={role:"WBD_DUAL_RUST_TCP_OWNER_STOP" in p.fixture_log.read_text() for role,p in (("client",client),("server",server))}
        if row["status"]=="MEASURED_EXACT" and (any(row["product_exit"].values()) or not all(row["owner_stop"].values())):
            row["status"]="DELIVERED_EXACT_STOP_UNQUALIFIED"
    except Exception as err:
        row["error"]=repr(err)
    finally:
        for proc in (app,origin,client,server):
            if proc and proc.poll() is None:h.stop(proc)
        save(d/"result.json",row)
        print("QOS_WEAK_DOWNLOAD "+json.dumps(row),flush=True)
    return row

try:
    h.make()
    (O/"route-key.hex").write_text(hashlib.sha256(("QOS-WEAK/"+os.environ["GITHUB_RUN_ID"]).encode()).hexdigest()+"\n")
    (O/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
    h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-keyout",O/"key.pem","-out",O/"cert.pem","-subj","/CN=wbd-h2228.example.test","-addext","subjectAltName=DNS:wbd-h2228.example.test")
    for name in ("route-key.hex","users.json","key.pem"):(O/name).chmod(0o600)
    rows=[case(k) for k in ORDER]
    save(O/"summary.json",{"order":ORDER,"loss":LOSS,"rows":rows})
    print("QOS_WEAK_SUMMARY "+json.dumps([{"variant":r["variant"],"status":r["status"],"mbps":r.get("download_mbps"),"first_120s_mbps":r.get("first_120s_mbps"),"cpu":r.get("cpu_s_per_gib"),"observed_loss":r.get("observed_loss")} for r in rows]),flush=True)
    assert all(r["status"]=="MEASURED_EXACT" for r in rows)
finally:
    for name in ("route-key.hex","users.json","key.pem","cert.pem"):(O/name).unlink(missing_ok=True)
    for n in reversed(h.N):subprocess.run(["ip","netns","del",n],check=False)
