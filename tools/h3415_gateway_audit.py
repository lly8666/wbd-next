#!/usr/bin/env python3
"""Frozen H3414: real managed-default shared-server gateway ICMP audit."""
import hashlib,json,os,platform,re,secrets,signal,subprocess,tempfile,time
from pathlib import Path
import h3412_xor_real_perf as p
from m0_outer_business import exchange

h=p.h
ROOT=Path("linux-plan029-public-bundle").resolve()
O=Path(os.environ["H3415_OUT"]).resolve()
GW="10.66.0.1"
ORIGIN="198.18.77.2"
SITE="h3415-gateway.example.test"
CASES=(("normal","A"),("normal","B"),("fec-fixed","B"),("fec-auto","B"))

def cap(ns,dev,out):
    q=h.spawn(ns,out,"tcpdump","--immediate-mode","-p","-n","-l","-s","96","-i",dev,"icmp and host "+GW)
    h.until(q,lambda:"listening on" in out.read_text(errors="replace"))
    return q

def stopcap(q):
    if q and q.poll() is None:
        q.send_signal(signal.SIGINT)
        q.wait(timeout=5)

def icmp_ids(path,src,dst,kind):
    rows=path.read_text(errors="replace").splitlines()
    pat=re.compile(r"IP "+re.escape(src)+r" > "+re.escape(dst)+r": ICMP echo "+kind+r", id (\d+), seq (\d+)")
    return sorted({tuple(map(int,m.groups())) for row in rows if (m:=pat.search(row))})

def run(mode,arm):
    out=O/(mode+"-"+arm);out.mkdir();h.O=out
    row=dict(mode=mode,cipher=p.CIPHERS[arm],source=os.environ["PRODUCT_SOURCE"],status="INCOMPLETE")
    server=client=capture_c=capture_s=None
    try:
        p.make_topology()
        # Extend only the lab origin route/NAT to the managed /15.
        h.ns(h.T,"ip","route","del","10.66.0.0/24")
        h.ns(h.T,"ip","route","add","10.66.0.0/15","via","198.18.77.1")
        h.ns(h.S,"iptables","-t","nat","-D","POSTROUTING","-o","exit0","-s","10.66.0.0/24","-j","MASQUERADE")
        h.ns(h.S,"iptables","-t","nat","-A","POSTROUTING","-o","exit0","-s","10.66.0.0/15","-j","MASQUERADE")
        with tempfile.TemporaryDirectory(prefix="h3415-keys-") as tmp:
            k=Path(tmp);password=secrets.token_hex(16)
            for name,value in (("password",password),("users.json",json.dumps({"bench":password})),
                               ("route-key.hex",secrets.token_hex(32))):
                f=k/name;f.write_text(value+"\n");f.chmod(0o600)
            h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes",
                  "-keyout",str(k/"key.pem"),"-out",str(k/"cert.pem"),"-subj","/CN="+SITE,
                  "-addext","subjectAltName=DNS:"+SITE)
            (k/"key.pem").chmod(0o600)
            common=["--raw-interface","wan0","--server-name",SITE,"--route-key-hex-file",k/"route-key.hex","--outer-mtu","1460"]
            env=["env","LD_LIBRARY_PATH="+str(ROOT)]
            # Same parser defaults as managedArgs: shared server, default TUN and pool.
            server=h.spawn(h.S,out/"server.log",*env,ROOT/"wbd-v4-server",*common,
                           "--mode","shared","--local-ip","10.248.82.2","--local-port","443",
                           "--tun-name","wbds0","--users-file",k/"users.json",
                           "--tls-cert",k/"cert.pem","--tls-key",k/"key.pem")
            h.until(server,lambda:"V4_PUBLIC_MIXED_MULTI_SERVER_READY" in p.log(server))
            server_tun=json.loads(h.ns(h.S,"ip","-4","-j","addr","show","dev","wbds0"))[0]
            assert any(a["local"]==GW and a["prefixlen"]==15 for a in server_tun["addr_info"]),server_tun
            flags=["--fec-profile","6"] if mode=="fec-fixed" else []
            client=h.spawn(h.C,out/"client.log",*env,ROOT/"wbd-v4-client",*common,
                           "--mode",mode,*flags,"--local-ip","10.248.81.2","--local-port","44100",
                           "--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0",
                           "--username","bench","--password-file",k/"password","--auto-ip",
                           "--installation-id-file",k/"install","--tls-ca-pem",k/"cert.pem","--tls-verify-server",
                           "--record-cipher",p.CIPHERS[arm])
            h.until(client,lambda:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in p.log(client))
            row["cipher_receipts"]={"client":p.cipher_receipts(client,"client",arm)}
            server_receipt=re.compile(r"V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode=[a-z]+ profile=[0-9]+ cipher="+str(p.SOURCES[arm])+r" authenticated_TLS=1 original_Rust_M4=1")
            h.until(server,lambda:server_receipt.search(p.log(server)) is not None)
            row["cipher_receipts"]["server"]=server_receipt.search(p.log(server)).group(0)
            tun=json.loads(h.ns(h.C,"ip","-j","-4","addr","show","dev","wbdc0"))[0]
            lease=next(q["local"] for q in tun["addr_info"] if q["family"]=="inet")
            row["lease"]=lease
            assert lease.startswith("10.66.") and int(lease.split(".")[2])>=128,lease
            before=subprocess.run(p.nsargs(h.C,"ip","-4","route","get",GW),capture_output=True,text=True)
            row["gateway_route_before_fixture"]={"rc":before.returncode,"text":before.stdout+before.stderr}
            h.ns(h.C,"ip","route","replace","10.66.0.0/15","dev","wbdc0")
            h.ns(h.C,"ip","route","replace",ORIGIN+"/32","dev","wbdc0")
            row["gateway_route"]=h.ns(h.C,"ip","-4","route","get",GW,"from",lease)
            row["gateway_local_route"]=h.ns(h.S,"ip","-4","route","get",GW,"from",lease,"iif","wbds0")
            row["return_route"]=h.ns(h.S,"ip","-4","route","get",lease,"from",GW)
            assert "dev wbdc0" in row["gateway_route"] and "local" in row["gateway_local_route"] and "dev wbds0" in row["return_route"],row
            capture_c=cap(h.C,"wbdc0",out/"client-icmp.txt")
            capture_s=cap(h.S,"wbds0",out/"server-icmp.txt")
            probe=subprocess.run(p.nsargs(h.C,"ping","-4","-n","-I",lease,"-c","6","-i","0.2","-W","1",GW),
                                 capture_output=True,text=True,timeout=10)
            row["ping"]={"rc":probe.returncode,"stdout":probe.stdout,"stderr":probe.stderr}
            time.sleep(.3)
            stopcap(capture_c);stopcap(capture_s)
            for role in ("client","server"):
                path=out/(role+"-icmp.txt")
                row[role+"_icmp"]={"requests":icmp_ids(path,lease,GW,"request"),"replies":icmp_ids(path,GW,lease,"reply")}
            row["gateway_exact_6"]=probe.returncode==0 and re.search(r"6 packets transmitted, 6 received",probe.stdout) is not None
            row["four_stage_exact"]=len(row["client_icmp"]["requests"])==6 and all(
                row[role+"_icmp"][kind]==row["client_icmp"]["requests"] for role in ("client","server") for kind in ("requests","replies"))
            row["forwarded_exact"]=exchange(out,lambda *a:p.nsargs(h.T,*a),lambda *a:p.nsargs(h.C,*a),str,lease,ORIGIN,"198.18.77.1",tun["mtu"])
            row["stop"]={"client":p.stop_product(client,"client",h.C,"wbdc0"),"server":p.stop_product(server,"server",h.S,"wbds0")}
            row["status"]="PASS" if row["gateway_exact_6"] and row["four_stage_exact"] else "GATEWAY_FAILURE"
    except Exception as e:
        row["error"]=repr(e)
    finally:
        for q in (capture_c,capture_s):stopcap(q)
        for q in (client,server):
            if q and q.poll() is None:h.stop(q)
        for n in reversed(h.N):
            subprocess.run(["ip","netns","del",n],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        p.save(out/"result.json",row)
        print("H3415_GATEWAY_RESULT "+json.dumps({k:v for k,v in row.items() if k!="forwarded_exact"}),flush=True)
    return row["status"]

def main():
    assert os.environ["GITHUB_ACTIONS"]=="true" and os.geteuid()==0
    O.mkdir(parents=True,exist_ok=True)
    m=json.loads((ROOT/"manifest.json").read_text())
    assert m["source_sha"]==os.environ["PRODUCT_SOURCE"] and m["architecture"]==platform.machine()
    assert m["production_release"] is True and m["test_probe_exports"] is False
    for name,digest in m["sha256"].items():
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest()==digest,name
    statuses=[run(*case) for case in CASES]
    print("H3415_GATEWAY_SCOPED "+json.dumps(statuses),flush=True)
    return 0 if all(s=="PASS" for s in statuses) else 1

if __name__=="__main__":
    raise SystemExit(main())
