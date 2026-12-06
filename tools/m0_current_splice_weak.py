#!/usr/bin/env python3
"""Frozen L2 old/new product, weak bidirectional coverage with short-flow latency.
Reuse existing namespace and timed application fixture. No product instrumentation.
"""
import hashlib,json,os,pathlib,re,socket,subprocess,sys,time,statistics
from concurrent.futures import ThreadPoolExecutor
import m0_dual_rust_tcp_local as h

HOST="198.18.77.2"
BULK_PORT=5402
SMALL_PORT=5403
SECONDS=75
SMALL_COUNT=16
SMALL_BYTES=4096
SOURCE={"A":"26b11e2da236e909b73f461964c52d5a86d42dca","B":"068970293b66ef15686c367270d42ecd3b5bc01c"}
ARCH=os.environ.get("DUAL_TCP_ARCH","")
ROOTS={k:pathlib.Path("bundles",k).resolve() for k in SOURCE}
MANIFEST_DIGEST={
    "x86_64":{"A":"eee5c3b559e4d61c4acb880b32fd845f2fdf82eb6e314c3b64694a1241aa45c4","B":"0edd46ad64ffc017d3e6b3c49f9dcdfc4b05a1f9f088f8f57a750c41a58f06ac"},
    "aarch64":{"A":"d63d1dabacde9f05b27835f68d55c45640032fa8c815ced62860dc96b3ed2ae6","B":"828a2ee119a5b8fa6ce0f002597816532c487fefad4771d62eca3d2df91c0aed"}}
def read_all(s):
    data=bytearray()
    while True:
        b=s.recv(8192)
        if not b:return bytes(data)
        data.extend(b)
def payload(i):return hashlib.shake_256(("L2-small-"+str(i)).encode()).digest(SMALL_BYTES)
def small_origin():
    # Every small business request is independently echoed and closed.
    rows=[]
    def work(s):
        with s:
            s.settimeout(20)
            row={}
            try:
                data=read_all(s)
                row={"bytes":len(data),"sha256":hashlib.sha256(data).hexdigest(),"rx_eof":True}
                s.sendall(data);s.shutdown(socket.SHUT_WR)
            except Exception as e:row["error"]=repr(e)
            return row
    with socket.socket() as l,ThreadPoolExecutor(max_workers=4) as pool:
        l.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        l.bind((HOST,SMALL_PORT));l.listen(32);l.settimeout(25)
        print("SMALL_READY",flush=True)
        jobs=[]
        for _ in range(SMALL_COUNT):
            try:s,_=l.accept()
            except socket.timeout:break
            jobs.append(pool.submit(work,s))
        rows=[j.result() for j in jobs]
    print(json.dumps({"rows":rows}),flush=True)
def small_client():
    start=time.monotonic()
    def work(i):
        due=start+5+3*i
        time.sleep(max(0,due-time.monotonic()))
        t=time.monotonic();data=payload(i);r={"index":i,"start_s":t-start,"sha256":hashlib.sha256(data).hexdigest()}
        try:
            with socket.create_connection((HOST,SMALL_PORT),timeout=15) as s:
                s.settimeout(15)
                s.sendall(data);s.shutdown(socket.SHUT_WR)
                reply=read_all(s)
                r.update(exact=reply==data,bytes=len(reply),rx_eof=True)
        except Exception as e:r.update(exact=False,error=repr(e))
        r["elapsed_s"]=time.monotonic()-t
        return r
    with ThreadPoolExecutor(max_workers=4) as pool:rows=list(pool.map(work,range(SMALL_COUNT)))
    print(json.dumps({"rows":rows}),flush=True)
def read_json(p):return json.loads(p.read_text().splitlines()[-1])
def manifest(k):
    root=ROOTS[k];p=root/"manifest.json";m=json.loads(p.read_text())
    assert m["source_sha"]==SOURCE[k] and m["architecture"]==ARCH
    digest=hashlib.sha256(p.read_bytes()).hexdigest()
    assert digest==MANIFEST_DIGEST[ARCH][k]
    for name in ("wbd-v4-client","wbd-v4-server","libwbd_engine.so"):
        assert hashlib.sha256((root/name).read_bytes()).hexdigest()==m["sha256"][name]
    return {"manifest":m,"manifest_sha256":digest}
def cpu(p):
    fields=pathlib.Path(f"/proc/{p.pid}/stat").read_text().rsplit(")",1)[1].split()
    return int(fields[11])+int(fields[12])
def host():return list(map(int,pathlib.Path("/proc/stat").read_text().splitlines()[0].split()[1:9]))
def qdisc():return {d:next(x for x in json.loads(h.ns(h.R,"tc","-s","-j","qdisc","show","dev",d)) if x["kind"]=="netem") for d in ("rc0","rs0")}
def leg(i,k,direction):
    d=h.O/f"{i}-{k}";d.mkdir();root=ROOTS[k];procs=[]
    row={"leg":k,"index":i,"direction":direction,"source_sha":SOURCE[k],"status":"INCOMPLETE"}
    def spawn(n,name,*args):
        p=h.spawn(n,d/name,*args);procs.append(p);return p
    try:
        h.shape(False)
        common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",h.O/"route-key.hex","--mode","normal","--outer-repair","on","--outer-mtu","1460"]
        env=["WBD_M0_ACK_PROBE=2"] if k=="B" else []
        env+=["LD_LIBRARY_PATH="+str(root)]
        sf=["--tcp-proxy-cc","bbr","--tcp-proxy-port","46180"] if k=="A" else ["--dual-rust-tcp"]
        cf=[] if k=="A" else ["--dual-rust-tcp"]
        server=spawn(h.S,"server.log","env",*env,root/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",h.O/"users.json","--lease-pool","10.66.0.128/25","--tls-cert",h.O/"cert.pem","--tls-key",h.O/"key.pem",*common,*sf)
        h.until(server,lambda:"V4_PUBLIC_MULTI_SERVER_READY role=server port=443" in (d/"server.log").read_text())
        client=spawn(h.C,"client.log","env",*env,root/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.248.81.2","--local-port",str(44100+i*2),"--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0","--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",d/"install",*common,*cf)
        h.until(client,lambda:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in (d/"client.log").read_text())
        h.until(server,lambda:("WBD_TCP_SPLICE_READY" if k=="A" else "WBD_DUAL_RUST_TCP_OWNER_START") in (d/"server.log").read_text())
        if k=="B":assert "WBD_DUAL_RUST_TCP_OWNER_START" in (d/"client.log").read_text()
        h.ns(h.C,"ip","route","replace",HOST+"/32","dev","wbdc0")
        row["route"]=h.ns(h.C,"ip","route","get",HOST);assert "dev wbdc0" in row["route"]
        (d/"server-tun-qdisc.txt").write_text(h.ns(h.S,"tc","-s","qdisc","show","dev","wbds0"))
        script=pathlib.Path("tools/m0_dual_tcp_symmetric_matrix.py").resolve()
        small=pathlib.Path(__file__).resolve()
        origin=spawn(h.T,"origin.log",sys.executable,script,"peer","origin",direction,SECONDS,1)
        h.until(origin,lambda:"SOURCE_READY" in (d/"origin.log").read_text())
        so=spawn(h.T,"small-origin.log",sys.executable,small,"small-origin")
        h.until(so,lambda:"SMALL_READY" in (d/"small-origin.log").read_text())
        h.shape(True);row["qdisc_before"]=qdisc()
        ticks=os.sysconf("SC_CLK_TCK");pre=[cpu(server),cpu(client)];hp=host();t=time.monotonic()
        app=spawn(h.C,"app.log",sys.executable,script,"peer","client",direction,SECONDS,1)
        sc=spawn(h.C,"small-client.log",sys.executable,small,"small-client")
        app.wait(SECONDS+100);origin.wait(20);sc.wait(25);so.wait(30)
        elapsed=time.monotonic()-t;post=[cpu(server),cpu(client)];hz=host()
        row["seconds_wall"]=elapsed;row["qdisc_after"]=qdisc()
        row["netem_delta"]={dev:{key:row["qdisc_after"][dev][key]-row["qdisc_before"][dev][key] for key in ("bytes","packets","drops")} for dev in row["qdisc_after"]}
        c,s=read_json(d/"app.log"),read_json(d/"origin.log")
        row["client"]=c;row["origin"]=s
        row["small_client"]=read_json(d/"small-client.log");row["small_origin"]=read_json(d/"small-origin.log")
        assert app.returncode==origin.returncode==sc.returncode==so.returncode==0
        assert c["sent"]==s["received"] and s["sent"]==c["received"] and c["tx_sha256"]==s["rx_sha256"] and s["tx_sha256"]==c["rx_sha256"] and c["rx_end"]==s["rx_end"]=="eof" and not c["errors"] and not s["errors"]
        rx=s if direction=="up" else c
        assert rx["received"]>0 and (c["received"]==s["sent"]==0 if direction=="up" else s["received"]==c["sent"]==0)
        small_rows=row["small_client"]["rows"];origin_rows=row["small_origin"]["rows"]
        actual={x.get("sha256") for x in origin_rows if x.get("rx_eof") and x.get("bytes")==SMALL_BYTES and not x.get("error")}
        row["small_exact"]=sum(bool(x.get("exact") and x["sha256"] in actual) for x in small_rows)
        lat=sorted(x["elapsed_s"] for x in small_rows if x.get("exact") and x["sha256"] in actual)
        row["small_latency_s"]={"median":statistics.median(lat),"p95":lat[__import__("math").ceil(.95*len(lat))-1],"max":max(lat)} if lat else {}
        row["business_mbps"]=rx["steady_rx_bytes"]*8/(SECONDS-15)/1e6
        row["bulk_bytes"]=rx["received"]
        gib=(rx["received"]+row["small_exact"]*2*SMALL_BYTES)/2**30
        row["endpoint_cpu_s_per_gib"]=sum(b-a for a,b in zip(pre,post))/ticks/gib
        row["host_cpu_s_per_gib"]=sum(hz[j]-hp[j] for j in (0,1,2,5,6))/ticks/gib
        row["host_steal_ticks"]=hz[7]-hp[7]
        for dev in row["netem_delta"]:
            a=row["qdisc_before"][dev];b=row["qdisc_after"][dev];delta=row["netem_delta"][dev]
            assert abs(a["options"]["delay"]["delay"]-.2)<1e-8 and abs(b["options"]["delay"]["delay"]-.2)<1e-8
            assert delta["packets"]>0 and delta["drops"]>0
            delta["observed_drop_pct"]=100*delta["drops"]/(delta["packets"]+delta["drops"])
        h.stop(client);h.stop(server)
        sl=(d/"server.log").read_text();cl=(d/"client.log").read_text()
        assert client.returncode==server.returncode==0
        assert all("V4_PUBLIC_SHARED_TUN_STOP" in x and "reader_joined=1" in x for x in (sl,cl))
        assert "V4_PUBLIC_SERVER_MASQUERADE_STOP_DRAINED" in sl
        if k=="A":
            assert "WBD_TCP_SPLICE_STOP error=<nil>" in sl
            copies=[int(x) for x in re.findall(r"WBD_TCP_SPLICE_DONE .*?"+direction+r"=(\d+)",sl)]
            assert max(copies,default=0)>=rx["received"]
            row["splice_bulk_copies"]=copies
        else:
            assert all("WBD_DUAL_RUST_TCP_OWNER_STOP" in x for x in (sl,cl))
            row["native_final_flows"]={r:sum("WBD_M0_TCP_FLOW_FINAL " in x for x in l.splitlines()) for r,l in (("server",sl),("client",cl))}
        assert "TPROXY" not in h.ns(h.S,"iptables","-t","mangle","-S")
        row["status"]="MEASURED_EXACT" if row["small_exact"]==SMALL_COUNT else "INCOMPLETE_SMALL"
    except Exception as e:row["error"]=repr(e)
    finally:
        for p in reversed(procs):
            if p.poll() is None:
                try:h.stop(p)
                except Exception as e:row["cleanup_error"]=repr(e)
        (d/"install").unlink(missing_ok=True)
        h.save(d/"result.json",row)
    return row
def main():
    direction=os.environ["DUAL_TCP_DIRECTION"];order=os.environ["DUAL_TCP_SPLICE_ORDER"]
    assert direction in ("up","down") and order in ("ABBA","BAAB")
    manifests={k:manifest(k) for k in SOURCE}
    h.DELAY=200;h.LOSS=1
    rows=[]
    try:
        h.make()
        h.save(h.O/"builds.json",manifests)
        h.save(h.O/"runner.json",{"arch":ARCH,"uname":h.run("uname","-a"),"lscpu":h.run("lscpu"),"run_id":os.environ["GITHUB_RUN_ID"]})
        (h.O/"route-key.hex").write_text(hashlib.sha256(("L2"+os.environ["GITHUB_RUN_ID"]).encode()).hexdigest()+"\n")
        (h.O/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
        for name in ("route-key.hex","users.json"):(h.O/name).chmod(0o600)
        h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-out",str(h.O/"cert.pem"),"-keyout",str(h.O/"key.pem"),"-subj","/CN=wbd-h2228.example.test","-addext","subjectAltName=DNS:wbd-h2228.example.test")
        (h.O/"key.pem").chmod(0o600)
        for i,k in enumerate(order):
            r=leg(i,k,direction);rows.append(r)
            h.save(h.O/"summary.json",{"source_sha":os.environ["GITHUB_SHA"],"direction":direction,"order":order,"seconds":SECONDS,"loss_pct":1,"added_rtt_ms":400,"outer_mtu":1460,"rows":rows,"builds":manifests})
            print("H2754 "+json.dumps({k:r.get(k) for k in ("leg","status","business_mbps","endpoint_cpu_s_per_gib","small_exact","small_latency_s","error")}),flush=True)
        assert all(r["status"]=="MEASURED_EXACT" for r in rows), "incomplete actual business"
    finally:
        for name in ("route-key.hex","users.json","key.pem","cert.pem"):(h.O/name).unlink(missing_ok=True)
        for n in reversed(h.N):subprocess.run(["ip","netns","del",n],check=False)
if __name__=="__main__":
    if len(sys.argv)>1:
        {"small-origin":small_origin,"small-client":small_client}[sys.argv[1]]()
    else:main()
