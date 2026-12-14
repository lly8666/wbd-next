#!/usr/bin/env python3
"""H2884 frozen product: same-runner routed L4 TCP300 recovery comparison."""
import hashlib,json,os,pathlib,platform,re,socket,subprocess,sys,time
import m0_dual_rust_tcp_local as h
from m0_winxdp_pressure_tcp import exchange
from m0_h2847_cold_capacity import measure

HOST="198.18.77.2"
PORT=5402
SECONDS=300
GE0_JITTER=False
JITTER_SIDE='forward'
MODE=os.environ["H2849_MODE"]
ROOT=pathlib.Path("linux-plan029-public-bundle").resolve()
def peer(role,direction):
    client=role=="client"
    def work(s):
        with s:
            s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,67108864)
            s.setsockopt(socket.SOL_SOCKET,socket.SO_SNDBUF,16777216)
            s.settimeout(40)
            if client:
                s.sendall(b"L");assert s.recv(1)==b"R"
            else:
                assert s.recv(1)==b"L";s.sendall(b"R")
            send=(direction=="up")==client
            row=exchange(s,SECONDS,0,send,not send,False,long_tcp=True)
            print(json.dumps(row),flush=True)
            assert row["rx_end"]=="eof" and not row["errors"]
    if client:
        work(socket.create_connection((HOST,PORT),timeout=40))
    else:
        with socket.socket() as listener:
            listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
            listener.bind((HOST,PORT));listener.listen(1);listener.settimeout(90)
            print("SOURCE_READY",flush=True)
            work(listener.accept()[0])

def shape(loss):
    for dev in ("rc0","rs0"):
        args=["tc","qdisc","replace","dev",dev,"root","netem","delay","200ms"]
        forward_dev="rs0" if os.environ["H2831_DIRECTION"]=="up" else "rc0"
        jitter_here=(dev==forward_dev)==(JITTER_SIDE=="forward")
        if loss or jitter_here:
            args+=["20ms","50%","distribution","paretonormal"]
        if loss:
            p=25*(loss-.1)/(90-loss)
            args+=["loss","gemodel",f"{p:.8f}%","25%","90%","0.1%"]
        h.ns(h.R,*args,"limit","262144")

def qdisc():
    return {d:next(x for x in json.loads(h.ns(h.R,"tc","-s","-j","qdisc","show","dev",d)) if x["kind"]=="netem") for d in ("rc0","rs0")}
def cpu(p):
    v=pathlib.Path(f"/proc/{p.pid}/stat").read_text().rsplit(")",1)[1].split()
    return int(v[11])+int(v[12])
def host_cpu():
    return list(map(int,pathlib.Path("/proc/stat").read_text().splitlines()[0].split()[1:9]))
def read(p):
    return json.loads(p.read_text().splitlines()[-1])
def recovery(log,role):
    rows={}
    for m in re.finditer(r"WBD_M0_RECOVERY_PROBE leg="+role+r"-middle id=(\d+) open=(\d+) recovery=(\d+) loss=(\d+) armed=(\d+) attempts=(\d+) due=(\d+) sent=(\d+)",log):
        rows[m[1]]=list(map(int,m.groups()[1:]))
    return dict(zip(("open","recovery","loss","armed","attempts","due","sent"),map(sum,zip(*rows.values())))) if rows else None
def tcp_last(log,role):
    fields=("bytes_sent","bytes_acked","bytes_received","bytes_retrans","total_retrans","timeouts","recoveries","reord_seen","dsack_dups","undos")
    rows={}
    for l in log.splitlines():
        if "WBD_M0_TCP_INFO " not in l or "leg="+role+"-middle " not in l:continue
        ident=re.search(r"\bid=(\d+)",l)
        if not ident:continue
        row={k:int(m.group(1)) for k in fields if (m:=re.search(r"\b"+k+r": (\d+)",l))}
        if row:rows[ident[1]]=row
    return rows

def leg(index,direction,loss,on,variant,carrier):
    d=h.O/f"{index:02}-{direction}-ge{loss}-{'on' if on else 'off'}";d.mkdir()
    sender="client" if direction=="up" else "server"
    row={"index":index,"direction":direction,"loss":loss,"variant":variant,"source_sha":json.loads((ROOT/"manifest.json").read_text())["source_sha"],"recovery":on,"carrier":carrier,"sender":sender,"jitter_ms":20 if loss or GE0_JITTER else 0,"status":"INCOMPLETE"}
    procs=[]
    def spawn(ns,name,*args):
        p=h.spawn(ns,d/name,*args);procs.append(p);return p
    try:
        row["runner_calibration"]=measure()
        h.shape(False)
        common=["--server-name","wbd-h2228.example.test","--route-key-hex-file",h.O/"route-key.hex","--mode","fec-fixed" if MODE=="fixed" else "fec-auto" if MODE=="auto" else "normal","--outer-repair","on","--outer-mtu","1460"]+(["--fec-profile","6"] if MODE=="fixed" else [])
        envs={}
        for role,space,dev,peer_ip,gateway in (("client",h.C,"rc0","10.248.82.2","10.248.81.1"),("server",h.S,"rs0","10.248.81.2","10.248.82.1")):
            route=json.loads(h.ns(space,"ip","-j","route","get",peer_ip))[0]
            assert route["dev"]=="wan0" and route["gateway"]==gateway
            envs[role]=["-u","WBD_M0_NATIVE_EDT","-u","WBD_M0_ARCH_XSK_NEXT_HOP","-u","WBD_M0_ARCH_XSK_PEER","LD_LIBRARY_PATH="+str(ROOT),"WBD_M0_ACK_PROBE=2","WBD_M0_ACK_PROBE_PORT=5402","WBD_M0_RX_PACKET_STATS=1","WBD_FEC_MAX_PIPELINE="+("2" if MODE=="fixed" else "0"),"WBD_M0_MIDDLE_HEAD_REPAIR=0","WBD_M0_MIDDLE_RECOVERY_PROBE="+str(on if role==sender else 0)]
            if os.environ.get("H2896_HEAD_WITNESS")=="1":envs[role].append("WBD_M0_INNER_STALL_TRACE=1")
            if carrier=="raw":envs[role].append("WBD_M0_NATIVE_EDT=train8")
        server=spawn(h.S,"server.log","env",*envs["server"],ROOT/"wbd-v4-server","--raw-interface","wan0","--local-ip","10.248.82.2","--local-port","443","--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--users-file",h.O/"users.json","--lease-pool","10.66.0.128/25","--tls-cert",h.O/"cert.pem","--tls-key",h.O/"key.pem",*common)
        h.until(server,lambda:"V4_PUBLIC_MULTI_SERVER_READY role=server port=443" in (d/"server.log").read_text())
        client=spawn(h.C,"client.log","env",*envs["client"],ROOT/"wbd-v4-client","--raw-interface","wan0","--local-ip","10.248.81.2","--local-port",str(44100+index*16),"--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0","--username","bench","--password","DUAL-TCP-FIXTURE","--auto-ip","--installation-id-file",d/"install","--rotation-interval","0s",*common)
        h.until(client,lambda:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in (d/"client.log").read_text())
        h.until(server,lambda:"WBD_DUAL_RUST_TCP_OWNER_START" in (d/"server.log").read_text())
        assert "WBD_DUAL_RUST_TCP_OWNER_START" in (d/"client.log").read_text()
        h.ns(h.C,"ip","route","replace",HOST+"/32","dev","wbdc0")
        assert "dev wbdc0" in h.ns(h.C,"ip","route","get",HOST)
        path=pathlib.Path(__file__).resolve()
        origin=spawn(h.T,"origin.log",sys.executable,path,"peer","origin",direction)
        h.until(origin,lambda:"SOURCE_READY" in (d/"origin.log").read_text())
        shape(loss)
        row["sender_qdisc_before"]={role:json.loads(h.ns(space,"tc","-s","-j","qdisc","show","dev","wan0")) for role,space in (("client",h.C),("server",h.S))}
        assert all(any(q["kind"]=="fq" for q in qs) for qs in row["sender_qdisc_before"].values())
        before=qdisc();pre=[cpu(server),cpu(client)];hp=host_cpu()
        app=spawn(h.C,"app.log",sys.executable,path,"peer","client",direction)
        app.wait(SECONDS+135);origin.wait(20)
        after=qdisc();post=[cpu(server),cpu(client)];hz=host_cpu()
        row["sender_qdisc_after"]={role:json.loads(h.ns(space,"tc","-s","-j","qdisc","show","dev","wan0")) for role,space in (("client",h.C),("server",h.S))}
        row["endpoint_cpu_s"]={role:(b-a)/os.sysconf("SC_CLK_TCK") for role,a,b in zip(("server","client"),pre,post)}
        row["qdisc_before"]=before;row["qdisc_after"]=after;row["jitter_side"]=JITTER_SIDE
        row["netem_delta"]={dev:{k:after[dev][k]-before[dev][k] for k in ("bytes","packets","drops")} for dev in before}
        assert app.returncode==origin.returncode==0
        c,s=read(d/"app.log"),read(d/"origin.log")
        tx,rx=(c,s) if direction=="up" else (s,c)
        row.update(tx=tx,rx=rx)
        assert c["sent"]==s["received"] and s["sent"]==c["received"] and c["tx_sha256"]==s["rx_sha256"] and s["tx_sha256"]==c["rx_sha256"]
        assert c["rx_end"]==s["rx_end"]=="eof" and not c["errors"] and not s["errors"] and tx["sent"]==rx["received"]>0 and tx["received"]==rx["sent"]==0
        assert tx["tx_end"]=="deadline" and len(rx["rx_bytes_per_second"])==SECONDS
        gib=rx["received"]/2**30;ticks=os.sysconf("SC_CLK_TCK")
        row.update(steady_mbps=rx["steady_rx_bytes"]*8/285/1e6,window_mbps=sum(rx["rx_bytes_per_second"])*8/300/1e6,max_steady_gap_s=rx["max_steady_window_rx_gap_s"],gaps5=sum(x["steady_clipped_duration_s"]>=5 for x in rx["rx_gap_episodes_ge_200ms"]),gaps10=sum(x["steady_clipped_duration_s"]>=10 for x in rx["rx_gap_episodes_ge_200ms"]),zero_receive_seconds=sum(n==0 for n in rx["rx_bytes_per_second"]),endpoint_cpu_s_per_gib=sum(b-a for a,b in zip(pre,post))/ticks/gib,host_cpu_s_per_gib=sum(hz[j]-hp[j] for j in (0,1,2,5,6))/ticks/gib)
        for dev,delta in row["netem_delta"].items():
            forward_dev="rs0" if direction=="up" else "rc0"
            jitter_here=(dev==forward_dev)==(JITTER_SIDE=="forward")
            expected={"delay":.2,"jitter":.02,"correlation":.5} if loss or jitter_here else {"delay":.2}
            for snap in (before,after):
                opts=snap[dev]["options"]
                actual=opts["delay"]
                assert all(actual.get(k)==v for k,v in expected.items()) and ("jitter" in expected or actual.get("jitter",0)==0),(dev,opts)
                if not loss:assert not any(k.startswith("loss") for k in opts),opts
            assert delta["packets"]>0 and delta["bytes"]>0
            delta["observed_drop_pct"]=100*delta["drops"]/(delta["packets"]+delta["drops"])
            assert (loss-2<=delta["observed_drop_pct"]<=loss+2) if loss else delta["drops"]==0
        h.stop(client);h.stop(server)
        assert client.returncode==server.returncode==0
        row["native"]={}
        for role in ("client","server"):
            log=(d/(role+".log")).read_text(errors="replace")
            assert "WBD_DUAL_RUST_TCP_OWNER_STOP" in log and "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log
            if carrier=="l4":
                assert any("WBD_M0_ARCH_L4 active=1 tx_only=1 actual_zerocopy=0" in l and "routed=1" in l for l in log.splitlines())
                stops=[dict(re.findall(r"(\w+)=(\d+)",l)) for l in log.splitlines() if "WBD_M0_ARCH_L4_STOP " in l]
                assert stops and all(int(x["published"])>0 and x["published"]==x["completed"] and x["pending"]=="0" for x in stops),stops
            else:
                assert "WBD_M0_ARCH_L4 active=1" not in log
                assert any("WBD_M0_TCP_EDT " in l and "mode=8" in l for l in log.splitlines()),role
                if role==sender:assert any("WBD_M0_TCP_EDT " in l and re.search(r"planned_copied=[1-9]\d*",l) for l in log.splitlines()),role
            assert "WBD_M0_TCP_M4_CLOCK " in log
            fec_marker="V4_PUBLIC_FEC2_READBACK role=client" if role=="client" else "V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server"
            if MODE=="fixed":assert any(fec_marker in l and "mode=fixed" in l and "profile=6" in l and "applied=1" in l and "pending=false" in l for l in log.splitlines())
            elif MODE=="normal":assert "WBD_FEC_MAX_PIPELINE_START " not in log
            elif MODE=="auto":assert "mode=auto" in log or "mode=fec-auto" in log,role
            counters=recovery(log,role)
            assert (counters is not None)==(bool(on) and role==sender), (role,counters)
            row["native"][role]={"recovery_last_observed":counters,"tcp_last_observed":tcp_last(log,role),"copy_stop":[l for l in log.splitlines() if "WBD_M0_ARCH_L4_STOP " in l],"m4":[l for l in log.splitlines() if "WBD_M0_TCP_M4_CLOCK " in l],"tcp_final":[l for l in log.splitlines() if "WBD_M0_TCP_FLOW_FINAL " in l or "WBD_M0_TCP_FLOW_STOP " in l],"pipeline":[l for l in log.splitlines() if "WBD_FEC_MAX_PIPELINE_STOP " in l],"edt":[l for l in log.splitlines() if "WBD_M0_TCP_EDT " in l],"sack_merge":[l for l in log.splitlines() if "WBD_M0_SACK_MERGE " in l][-2:],"ingress":[l for l in log.splitlines() if "WBD_M0_TCP_INGRESS " in l or "V4_PUBLIC_SHARED_TUN_STOP " in l][-8:]}
            region_rows={m[1]:list(map(int,m.groups()[1:])) for m in re.finditer(r"WBD_M0_RECOVERY_REGION leg="+role+r"-middle id=(\d+) waves=(\d+) neighbours=(\d+) bytes=(\d+) early=(\d+)",log)}
            assert bool(region_rows)==(on in (3,4,5,6,7,8,9) and role==sender),(role,region_rows)
            row["native"][role]["region_last_observed"]=dict(zip(("waves","neighbours","bytes","early"),map(sum,zip(*region_rows.values())))) if region_rows else None
            progress_rows={m[1]:list(map(int,m.groups()[1:])) for m in re.finditer(r"WBD_M0_RECOVERY_PROGRESS leg="+role+r"-middle id=(\d+) first=(\d+) extra=(\d+) deferred=(\d+) converted=(\d+)",log)}
            assert bool(progress_rows)==(on in (5,6,7,8,9) and role==sender),(role,progress_rows)
            assert all(extra<=first//10 for first,extra,_,_ in progress_rows.values()),progress_rows
            row["native"][role]["progress_last_observed"]=dict(zip(("first","extra","deferred","converted"),map(sum,zip(*progress_rows.values())))) if progress_rows else None
            sparse_rows={m[1]:list(map(int,m.groups()[1:])) for m in re.finditer(r"WBD_M0_RECOVERY_SPARSE leg="+role+r"-middle id=(\d+) waves=(\d+) segments=(\d+) bytes=(\d+)",log)}
            assert bool(sparse_rows)==(on in (8,9) and role==sender),(role,sparse_rows)
            row["native"][role]["sparse_last_observed"]=dict(zip(("waves","segments","bytes"),map(sum,zip(*sparse_rows.values())))) if sparse_rows else None
            pressure_rows={m[1]:list(map(int,m.groups()[1:])) for m in re.finditer(r"WBD_M0_RECOVERY_PRESSURE leg="+role+r"-middle id=(\d+) tightened=(\d+) waves=(\d+) head_bytes=(\d+)",log)}
            assert bool(pressure_rows)==(on==9 and role==sender),(role,pressure_rows)
            row["native"][role]["pressure_last_observed"]=dict(zip(("tightened","waves","head_bytes"),map(sum,zip(*pressure_rows.values())))) if pressure_rows else None
            # Preserve actual outer repair receipts, not inferred copies.
            if os.environ.get("H2896_HEAD_WITNESS")=="1":
                head_events=[l for l in log.splitlines() if "WBD_H2872_HEAD " in l]
                row["native"][role]["head_witness_counts"]={stage:sum("stage="+stage+" " in l for l in head_events) for stage in ("rto","generate","m4","m4_ack","watch","auth_ingress","owner_input","paws_reject","seq_reject","insert","ack_emit","ack_input")}
            markers=[l for l in log.splitlines() if "V4_PUBLIC_M2_OUTER role="+role+" " in l]
            row["native"][role]["outer_last_observed"]=dict(re.findall(r"(\w+)=(\d+)",markers[-1])) if markers else None
        row["netem_observed_bytes_per_app_byte"]=sum(v["bytes"] for v in row["netem_delta"].values())/rx["received"]
        assert all(row["native"][role]["tcp_last_observed"] for role in ("client","server"))
        if MODE=="fixed":assert any(re.search(r"depth=2 source_copied=[1-9]\d* repair_copied=[1-9]\d*",l) for l in row["native"][sender]["pipeline"])
        row["status"]="MEASURED_EXACT"
        row["mode"]=MODE
    except Exception as e:
        row["error"]=repr(e)
    finally:
        for p in reversed(procs):
            if p.poll() is None:
                try:h.stop(p)
                except Exception as e:row["cleanup_error"]=repr(e)
        (d/"install").unlink(missing_ok=True)
        h.save(d/"result.json",row)
        print("WBD_LINUX_RECOVERY_PAIR "+json.dumps({k:v for k,v in row.items() if k not in ("tx","rx","qdisc_before","qdisc_after")}),flush=True)
    return row
def main():
    global ROOT,GE0_JITTER,JITTER_SIDE
    order=os.environ["RECOVERY_ORDER"];assert order in ("ABBA","BAAB")
    track=os.environ["H2855_TRACK"];assert track in ("recovery","recovery1","recovery0","region0","region2","early0","early3","progress4","urgent5","urgent4","probebw6","probebw4","sparse7","sparse4","pressure8","pressure0","pressureclean")
    path=os.environ["H2855_PATH"];assert path in ("raw","l4")
    ROOT=pathlib.Path("product-C").resolve()
    m=json.loads((ROOT/"manifest.json").read_text());assert m["source_sha"]==os.environ["SOURCE_C"] and m["architecture"]==platform.machine()
    for n in ("wbd-v4-client","wbd-v4-server","libwbd_engine.so"):
        assert hashlib.sha256((ROOT/n).read_bytes()).hexdigest()==m["sha256"][n]
    manifests={"B":m,"C":m}
    h.save(h.O/"build.json",manifests)
    rows=[]
    try:
        # Same fq setup for both arms; L4 deliberately bypasses it.
        os.environ.pop("WBD_M0_NATIVE_EDT",None)
        h.make()
        for endpoint in (h.C,h.S):
            h.ns(endpoint,"tc","qdisc","replace","dev","wan0","root","fq")
        (h.O/"route-key.hex").write_text(hashlib.sha256(("linux-recovery-"+os.environ["GITHUB_RUN_ID"]).encode()).hexdigest()+"\n")
        (h.O/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
        for n in ("route-key.hex","users.json"):(h.O/n).chmod(0o600)
        h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes","-out",str(h.O/"cert.pem"),"-keyout",str(h.O/"key.pem"),"-subj","/CN=wbd-h2228.example.test","-addext","subjectAltName=DNS:wbd-h2228.example.test")
        (h.O/"key.pem").chmod(0o600)
        direction=os.environ["H2831_DIRECTION"];loss=int(os.environ["H2831_LOSS"])
        assert path=="l4" and ((track=="pressureclean" and MODE=="normal" and loss==0) or (track!="pressureclean" and (loss==5 if MODE=="normal" else loss==20)))
        for arm in order:
            variant="B" if arm=="A" else "C";GE0_JITTER=True;JITTER_SIDE="forward"
            carrier="l4"
            on=(9 if track.startswith("pressure") else 8 if track.startswith("sparse") else 7 if track.startswith("probebw") else 6 if track.startswith("urgent") else 5 if track=="progress4" else 4 if track.startswith("early") else 3 if track.startswith("region") else 1 if track=="recovery0" else 2) if variant=="C" else (8 if track=="pressure8" else 7 if track=="sparse7" else 6 if track=="probebw6" else 5 if track=="urgent5" else 4 if track in ("progress4","urgent4","probebw4","sparse4") else 3 if track=="early3" else 2 if track=="region2" else 1 if track=="recovery1" else 0)
            rows.append(leg(len(rows),direction,loss,on,variant,carrier))
            h.save(h.O/"summary.json",{"sources":manifests,"fixture_source":os.environ["GITHUB_SHA"],"order":order,"track":track,"rows":rows})
        assert all(r["status"]=="MEASURED_EXACT" for r in rows),"one or more incomplete periods"
    finally:
        for n in ("route-key.hex","users.json","key.pem","cert.pem"):(h.O/n).unlink(missing_ok=True)
        for n in reversed(h.N):subprocess.run(["ip","netns","del",n],check=False)
if __name__=="__main__":
    if len(sys.argv)>1:peer(sys.argv[2],sys.argv[3])
    else:main()
