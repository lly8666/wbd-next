#!/usr/bin/env python3
"""Uninstrumented actual TCP+UDP mixed-pressure comparison. Reuse proven kernel apps."""
import hashlib,json,os,pathlib,re,subprocess,sys,tempfile,time
import m0_dual_rust_tcp_local as h
import m0_h2953_mixed as app
from m0_udp_up_capacity import account

ROOTS={"A":pathlib.Path("product-A").resolve(),"B":pathlib.Path("product-B").resolve()}
MODE=os.environ["H2849_MODE"];DIRECTION=os.environ["H2831_DIRECTION"]
SECONDS=app.SECONDS;RATE=app.UDP_RATE;SIZE=app.UDP_SIZE
BASELINE="59d40c4a53c6a7c0cf75033eb71a3eda14a9a74d"
def stats(p):
    status=pathlib.Path(f"/proc/{p.pid}/status").read_text()
    return {"ticks":app.cpu(p),**{k:int(v) for k,v in re.findall(r"^(VmRSS|VmHWM):\s+(\d+)",status,re.M)}}
def prepare():
    h.make()
    for endpoint in (h.C,h.S):h.ns(endpoint,"tc","qdisc","replace","dev","wan0","root","fq")
    h.ns(h.T,"tc","qdisc","replace","dev","app0","root","fq")
    for space in (h.C,h.T):h.ns(space,"sysctl","-qw","net.ipv4.tcp_congestion_control=cubic")
def shape(loss):
    for dev in ("rc0","rs0"):
        args=["tc","qdisc","replace","dev",dev,"root","netem"]
        if loss:args+=["delay","200ms","20ms","50%","distribution","paretonormal","loss","gemodel",f"{25*(loss-.1)/(90-loss):.8f}%","25%","90%","0.1%"]
        else:args+=["delay","0ms"]
        h.ns(h.R,*args,"limit","262144")
def arm(index,variant,loss,certs,*,tun_gso=None):
    root=ROOTS[variant];dest=h.O/f"{index:02}-{variant}-ge{loss}";dest.mkdir()
    row={"arm":variant,"mode":MODE,"direction":DIRECTION,"loss_profile":loss,"source":json.loads((root/"manifest.json").read_text())["source_sha"],
         "udp_target_mbps":RATE/1e6,"source_seconds":SECONDS,"status":"INCOMPLETE"}
    procs=[]
    def spawn(ns,name,*args):
        p=h.spawn(ns,dest/name,*args);procs.append(p);return p
    try:
        shape(0)
        game=MODE.startswith("game")
        common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",certs/"route-key.hex",
                "--mode",MODE[:5] if game else ("normal" if MODE=="normal" else "fec-"+MODE),"--outer-mtu","1460"]
        common+=(["--game-fec","fixed6"] if game else ["--fec-profile","6"] if MODE=="fixed" else [])
        env=["env","-u","WBD_FEC_MAX_PIPELINE","LD_LIBRARY_PATH="+str(root)]
        s=spawn(h.S,"server.log",*env,root/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",certs/"users.json","--lease-pool","10.66.0.128/25","--tls-cert",certs/"cert.pem","--tls-key",certs/"key.pem",*common)
        h.until(s,lambda:("V4_PUBLIC_GAME_MULTI_SERVER_READY role=server port=443" if game else "V4_PUBLIC_MULTI_SERVER_READY role=server port=443") in s.fixture_log.read_text())
        if tun_gso is not None:
            env.append("WBD_LINUX_TUN_RX_GSO="+str(int(tun_gso)))
        c=spawn(h.C,"client.log",*env,root/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.248.81.2","--local-port",str(44100+index*16),"--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0","--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",certs/f"install-{index}","--rotation-interval","0s",*common)
        h.until(c,lambda:("V4_ORIGINAL_GO_GAME_NATIVE_READY role=client" if game else "V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client") in c.fixture_log.read_text())
        h.until(s,lambda:"WBD_DUAL_RUST_TCP_OWNER_START" in s.fixture_log.read_text())
        h.ns(h.C,"ip","route","replace",app.HOST+"/32","dev","wbdc0")
        lease=json.loads(h.ns(h.C,"ip","-j","route","get",app.HOST))[0]["prefsrc"]
        gate=dest/"load-go";path=pathlib.Path(app.__file__).resolve()
        load=["env","WBD_M0_FIXTURE_LOAD_GO="+str(gate),"WBD_UDP_RATE_MBPS="+str(RATE//1_000_000)]
        token=f"{os.environ['GITHUB_RUN_ID']}-{index}";port=str(15404+index)
        uo=spawn(h.T,"udp-origin.log",*load,sys.executable,path,"udp","origin",DIRECTION,lease,gate,port,token)
        h.until(uo,lambda:"UDP_READY" in uo.fixture_log.read_text())
        uc=spawn(h.C,"udp-app.log",*load,sys.executable,path,"udp","client",DIRECTION,lease,gate,port,token)
        for p in (uo,uc):h.until(p,lambda p=p:"LOAD_READY" in p.fixture_log.read_text())
        # Only P1 requests a path impaired from the first business SYN.
        # Leave control setup unchanged and do not reset netem at the load gate.
        cold_ge = loss and os.getenv("WBD_P1_GE_FROM_SYN")=="1"
        if cold_ge: shape(loss)
        row["ge_from_business_syn"]=bool(cold_ge)
        origin=spawn(h.T,"origin.log",*load,sys.executable,path,"peer","origin",DIRECTION)
        h.until(origin,lambda:"SOURCE_READY" in origin.fixture_log.read_text())
        client=spawn(h.C,"app.log",*load,sys.executable,path,"peer","client",DIRECTION)
        for p in (origin,client):h.until(p,lambda p=p:"LOAD_READY" in p.fixture_log.read_text())
        if not cold_ge: shape(loss)
        row["qdisc_before"]=app.qdisc()
        pre={r:stats(p) for r,p in (("server",s),("client",c))}
        hp=app.host_cpu()
        gate_ns=time.monotonic_ns()+250_000_000;tmp=gate.with_suffix(".pending");tmp.write_text(str(gate_ns));tmp.replace(gate)
        for p in (uc,uo,client,origin):
            p.wait(SECONDS+100)
        post={r:stats(p) for r,p in (("server",s),("client",c))}
        hz=app.host_cpu()
        row["qdisc_after"]=app.qdisc()
        a,b=(app.read(uc.fixture_log),app.read(uo.fixture_log)) if DIRECTION=="up" else (app.read(uo.fixture_log),app.read(uc.fixture_log))
        x,y=(app.read(client.fixture_log),app.read(origin.fixture_log)) if DIRECTION=="up" else (app.read(origin.fixture_log),app.read(client.fixture_log))
        row.update(udp_tx=a,udp_rx=b,tcp_tx=x,tcp_rx=y,app_exit_codes=[p.returncode for p in (uc,uo,client,origin)])
        row["tcp_exact"]=(x["sent"]==y["received"] and y["sent"]==x["received"] and x["tx_sha256"]==y["rx_sha256"] and y["tx_sha256"]==x["rx_sha256"] and x["rx_end"]==y["rx_end"]=="eof" and not x["errors"] and not y["errors"])
        row["udp_account"]=account(a,b,require_offer=False)
        t=y["rx_bytes_per_second"];u=b["rx_unique_by_local_s"]
        delivered=y["received"]+b["received"]*SIZE;gib=delivered/2**30;ticks=os.sysconf("SC_CLK_TCK")
        row.update(tcp_window_mbps=sum(t)*8/SECONDS/1e6,udp_window_mbps=sum(u)*SIZE*8/SECONDS/1e6,
            mixed_window_mbps=(sum(t)+sum(u)*SIZE)*8/SECONDS/1e6,
            tcp_zero_seconds=sum(v==0 for v in t),max_full_gap_s=y["mixed_tcp_max_no_rx_s"],
            endpoint_cpu_s_per_gib=sum(post[k]["ticks"]-pre[k]["ticks"] for k in pre)/ticks/gib if gib else None,
            host_cpu_s_per_gib=sum(hz[j]-hp[j] for j in (0,1,2,5,6))/ticks/gib if gib else None,
            memory_before=pre,memory_after=post,udp_missing=a["sent"]-b["received"])
        row["status"]="MEASURED" if row["tcp_exact"] else "MEASURED_TCP_INTEGRITY_FAILURE"
        for p in (c,s):
            try:h.stop(p)
            except Exception as e:row.setdefault("stop_errors",[]).append(repr(e))
        row["native"]={}
        for role,p in (("client",c),("server",s)):
            log=p.fixture_log.read_text(errors="replace")
            row["native"][role]=[l for l in log.splitlines() if any(m in l for m in (
                "FEC2_RX_CAP","FEC_PIPELINE_STOP","FEC_MAX_PIPELINE_STOP","FEC_RX","WBD_M0_ARCH_L4_STOP","WBD_DUAL_RUST_TCP_OWNER_STOP","V4_PUBLIC_SHARED_TUN_STOP","WBD_M0_WORK_CREDIT_STOP","WBD_M0_WORK_SOURCE_STOP"))]
    except Exception as e:
        row["error"]=repr(e)
    finally:
        for p in reversed(procs):
            if p.poll() is None:
                try:h.stop(p)
                except Exception as e:row.setdefault("stop_errors",[]).append(repr(e))
        h.save(dest/"result.json",row)
    print("H2974_MIXED",json.dumps({k:v for k,v in row.items() if k not in ("udp_tx","udp_rx","tcp_tx","tcp_rx","qdisc_before","qdisc_after","native")}),flush=True)
    return row
def main():
    for key,root in ROOTS.items():
        m=json.loads((root/"manifest.json").read_text())
        assert m["source_sha"]==(BASELINE if key=="A" else os.environ["GITHUB_SHA"])
        subprocess.run(["sha256sum","-c","SHA256SUMS"],cwd=root,check=True)
    rows=[]
    try:
        prepare()
        with tempfile.TemporaryDirectory(prefix="h2974-cold-") as tmp:
            d=pathlib.Path(tmp)
            (d/"route-key.hex").write_text(hashlib.sha256(("H2974"+os.environ["GITHUB_RUN_ID"]).encode()).hexdigest()+"\n")
            (d/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
            h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-out",d/"cert.pem","-keyout",d/"key.pem","-subj","/CN=wbd-h2228.example.test","-addext","subjectAltName=DNS:wbd-h2228.example.test")
            for n in ("route-key.hex","users.json","key.pem"):(d/n).chmod(0o600)
            first=("A","B") if os.environ["H2974_ARCH"]=="x86_64" else ("B","A")
            for loss,order in ((0,first),(5,first[::-1])):
                for variant in order:
                    rows.append(arm(len(rows),variant,loss,d))
                    h.save(h.O/"summary.json",{"mode":MODE,"direction":DIRECTION,"rows":rows})
    finally:
        for n in reversed(h.N):subprocess.run(["ip","netns","del",n],check=False)
    assert all(x["status"]!="INCOMPLETE" for x in rows),[x["status"] for x in rows]
if __name__=="__main__":main()
