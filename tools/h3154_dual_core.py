"""Linux same-host Normal fixed6 download. One case per workflow, sequential arms."""
from pathlib import Path
import hashlib,json,os,re,subprocess,sys,tempfile,time,traceback
import m0_h2974_mixed as mixed
from m0_h2974_mixed import h,app

ROOT=Path('linux-plan029-public-bundle').resolve()
SELF=Path(__file__).resolve()
GE=int(os.environ["TRIAL_GE"])
N=int(os.environ["TRIAL_FLOWS"])
SECONDS=36 if GE else 24
app.SECONDS=app.udp_fixture.SECONDS=SECONDS
app.udp_fixture.ROUTED_TAIL_S=4
HZ=os.sysconf("SC_CLK_TCK")
MASK=sorted(os.sched_getaffinity(0))

def mask():
    # Prefer separate physical cores when the guest exposes topology.
    primary=MASK[0]
    def siblings(c):
        return Path(f"/sys/devices/system/cpu/cpu{c}/topology/thread_siblings_list").read_text().strip()
    other=next((i for i in MASK if siblings(i)!=siblings(primary)),MASK[1])
    return [primary,other]

def launch(idx,variant,d,certs,procs):
    cores=mask()
    def start(ns,file,*args):
        p=h.spawn(ns,d/file,*args)
        procs.append(p)
        return p
    def wait(p,marker):
        h.until(p,lambda:marker in p.fixture_log.read_text())
    mixed.shape(0)
    common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",certs/"route-key.hex",
            "--mode","fec-fixed","--outer-mtu","1460","--fec-profile","6"]
    env=["env","-u","WBD_FEC_MAX_PIPELINE","LD_LIBRARY_PATH="+str(ROOT),"WBD_M0_ACK_PROBE=2"]
    if not GE: env.append("WBD_M0_NATIVE_PACE_MBPS=0")
    s=start(h.S,"server.log","taskset","-c",",".join(map(str,cores)),*env,"WBD_H3154="+variant,
            ROOT/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443",
            "--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",certs/"users.json",
            "--lease-pool","10.66.0.128/25","--tls-cert",certs/"cert.pem","--tls-key",certs/"key.pem",*common)
    wait(s,"V4_PUBLIC_MULTI_SERVER_READY role=server port=443")
    c=start(h.C,"client.log","taskset","-c",",".join(str(i) for i in MASK if i not in cores),*env,
            ROOT/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.248.81.2","--local-port",str(44100+idx*16),
            "--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0","--username","bench",
            "--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",certs/f"install-{idx}","--rotation-interval","0s",*common)
    wait(c,"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client")
    wait(s,"WBD_DUAL_RUST_TCP_OWNER_START")
    h.ns(h.C,"ip","route","replace",app.HOST+"/32","dev","wbdc0")
    lease=json.loads(h.ns(h.C,"ip","-j","route","get",app.HOST))[0]["prefsrc"]
    gate=d/"load-go"
    cmd=["env","WBD_M0_FIXTURE_LOAD_GO="+str(gate),"WBD_UDP_RATE_MBPS=2",sys.executable,"-u",SELF]
    args=[lease,gate,str(15404+idx),f"{os.environ['GITHUB_RUN_ID']}-{idx}"]
    sender=start(h.T,"udp-origin.log",*cmd,"udp","origin",*args)
    wait(sender,"UDP_READY")
    receiver=start(h.C,"udp-client.log",*cmd,"udp","client",*args)
    for p in (sender,receiver): wait(p,"LOAD_READY")
    # Already impaired at the first real TCP SYN. Never reset netem after the preface.
    mixed.shape(GE)
    pairs=[]
    for flow in range(N):
        port=5402+flow*10
        tx=start(h.T,f"origin{flow}.log",*cmd,"tcp","origin",port)
        wait(tx,"SOURCE_READY")
        rx=start(h.C,f"client{flow}.log",*cmd,"tcp","client",port)
        pairs.append((tx,rx))
    for pair in pairs:
        for p in pair:wait(p,"LOAD_READY")
    def snapshot():
        return [app.cpu(s),app.cpu(c),app.thread_cpu(s),app.host_cpu(),app.qdisc(),time.monotonic()]
    pre=snapshot()
    tmp=gate.with_suffix(".tmp")
    tmp.write_text(str(time.monotonic_ns()+200_000_000))
    tmp.replace(gate)
    for p in procs[2:]:p.wait(SECONDS+80)
    post=snapshot()
    h.stop(c)
    h.stop(s)
    return pre,post,s,c,pairs,sender,receiver

def measure(idx,variant,certs):
    d=h.O/f"{idx:02}-{variant}"
    d.mkdir()
    procs=[]
    row=dict(variant=variant,ge=GE,flows=N,seconds=SECONDS,mask=mask(),ok=False)
    try:
        pre,post,s,c,pairs,sender,receiver=launch(idx,variant,d,certs,procs)
        results=[]
        for tx,rx in pairs:
            a,b=app.read(tx.fixture_log),app.read(rx.fixture_log)
            exact=(a["sent"]==b["received"]>0 and b["sent"]==a["received"] and a["tx_sha256"]==b["rx_sha256"]
                   and b["tx_sha256"]==a["rx_sha256"] and a["rx_end"]==b["rx_end"]=="eof" and not a["errors"] and not b["errors"])
            results.append(dict(bytes=b["received"],sha=b["rx_sha256"],exact=exact,mbps=sum(b["rx_bytes_per_second"])*8e-6/SECONDS,
                                max_gap=b["mixed_tcp_max_no_rx_s"],zero_s=b["rx_bytes_per_second"].count(0)))
        tx,rx=app.read(sender.fixture_log),app.read(receiver.fixture_log)
        account=mixed.account(tx,rx,require_offer=False)
        gib=(sum(v["bytes"] for v in results)+rx["received"]*app.UDP_SIZE)/2**30
        elapsed=post[5]-pre[5]
        times=[(post[i]-pre[i])/HZ for i in range(2)]
        diffs=[x-y for x,y in zip(post[3],pre[3])]
        row.update(tcp=results,mbps=sum(v["mbps"] for v in results),udp=account,udp_p99=rx["sample_oneway_p99_ms"],
                   udp_offer=tx["offer_mbps"],sender_s_gib=times[0]/gib,total_s_gib=sum(times)/gib,elapsed=elapsed,
                   cores=[v/elapsed for v in times],host_busy=1-(diffs[3]+diffs[4])/sum(diffs),
                   threads={f"{v['name']}-{tid}":(v["ticks"]-pre[2].get(tid,{"ticks":0})["ticks"])/HZ for tid,v in post[2].items()},
                   observed_loss={},middle={},stop_codes=[c.returncode,s.returncode])
        for dev,x in pre[4].items():
            y=post[4][dev]
            drops=y["drops"]-x["drops"]
            row["observed_loss"][dev]=100*drops/(drops+y["packets"]-x["packets"])
            if GE:
                assert y["options"]["delay"]["delay"]==.2 and "loss-gemodel" in y["options"] and drops>0
        for proc,role in ((c,"client"),(s,"server")):
            log=proc.fixture_log.read_text(errors="replace")
            assert "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log
            assert any(all(k in l for k in ("mode=fixed","profile=6","applied=1","pending=false")) for l in log.splitlines()),role
            row["middle"][role]=app.tcp_last(log,role)
        row["witness"]=[l for l in log.splitlines() if "H3154_" in l or "WBD_H3066_FIXED_REPAIR_STOP " in l or "WBD_LINUX_SERVER_CPU phase=start " in l]
        assert all(v['exact'] for v in results) and all(p.returncode==0 for p in procs[2:])
        assert c.returncode==s.returncode==0 and row['udp_p99'] is not None
        if variant=="base":assert "H3154_PIN" not in log
        else:
            main,helper,actual=map(int,re.search(r'H3154_PIN main=(\d+) helper=(\d+) actual=(\d+)',log).groups())
            assert helper==actual!=main and {main,helper}==set(mask())
            assert re.search(r'H3154_STOP worker=\S+ jobs=[1-9]',log)
            assert re.search('H3154_TCP output_frames=[1-9]' if variant=="A" else 'H3154_FEC ready_blocks=[1-9]',log)
        row["ok"]=True
    except Exception:
        row['error']=traceback.format_exc()[-1300:]
    finally:
        for p in reversed(procs):
            if p.poll() is None:
                try:h.stop(p)
                except Exception:row["ok"]=False
        h.save(d/"result.json",row)
        print("TRIAL",json.dumps(row),flush=True)
    return row

def main():
    os.umask(0o077)  # owner-only ephemeral identity and TLS input
    assert len(MASK)>=4 and N in (1,2) and GE in (0,20)
    assert app.UDP_SIZE==192 and app.UDP_RATE==2000000
    m=json.loads((ROOT/"manifest.json").read_text())
    assert m["source_sha"]==os.environ["PRODUCT_SOURCE"] and m["build_glibc"]=="glibc 2.31"
    assert not set(h.N).intersection(h.run("ip","netns","list").split())
    try:
        mixed.prepare()
        with tempfile.TemporaryDirectory(prefix="h3154-") as tmp:
            d=Path(tmp)
            (d/"route-key.hex").write_text(hashlib.sha256(os.urandom(32)).hexdigest()+"\n")
            (d/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
            h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes",
                "-out",d/"cert.pem","-keyout",d/"key.pem","-subj","/CN=wbd-h2228.example.test",
                "-addext","subjectAltName=DNS:wbd-h2228.example.test")
            order=["base","A","B"] if os.uname().machine=="x86_64" else ["B","A","base"]
            requested=os.environ.get("TRIAL_ORDER")
            if requested is not None:
                assert N in (1,2) and GE in (0,20) and requested in ("base,A","A,base","A","base")
                order=requested.split(",")
            rows=[measure(i,v,d) for i,v in enumerate(order)]
            h.save(h.O/"summary.json",dict(source=m["source_sha"],arch=m["architecture"],rows=rows))
            assert all(r["ok"] for r in rows)
    finally:
        for n in reversed(h.N):subprocess.run(["ip","netns","del",n],check=False)
if __name__=="__main__":
    if len(sys.argv)==1:main()
    elif sys.argv[1]=="udp":app.udp_peer(sys.argv[2],"down",*sys.argv[3:])
    else:
        app.PORT=int(sys.argv[3])
        app.peer(sys.argv[2],"down")
