#!/usr/bin/env python3
"""Actual installed WBD journald namespace server with an isolated native client."""
import json,os,re,subprocess,sys
from pathlib import Path
import h3412_xor_real_perf as p
from m0_outer_business import exchange

h=p.h
C="wbd3416client"
T="wbd3416origin"
GW="10.66.0.1"
ORIGIN="198.18.31.2"
PEER="wbd030peer"
EXIT="wbd030exit"
CTUN="wbd030cli"
STUN="wbd030tun"

def run(*args):return h.run(*map(str,args))
def ns(n,*args):return h.ns(n,*map(str,args))
def unchecked(*args):return subprocess.run(list(map(str,args)),stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)

def main():
    assert os.geteuid()==0 and os.environ["GITHUB_ACTIONS"]=="true" and os.environ["RUNNER_ENVIRONMENT"]=="github-hosted"
    root=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve();out.mkdir()
    manifest=json.loads((root/"manifest.json").read_text())
    assert manifest["source_sha"]==os.environ["PRODUCT_SOURCE"] and manifest["production_release"] is True
    rules=[
        ["-i",STUN,"-o",EXIT,"-s","10.66.0.0/15","-d",ORIGIN+"/32","-j","ACCEPT"],
        ["-i",EXIT,"-o",STUN,"-s",ORIGIN+"/32","-d","10.66.0.0/15","-j","ACCEPT"],
    ]
    installed=[];nat=False;moved=False;client=None;results=[]
    nat_rule=["-o",EXIT,"-s","10.66.0.0/15","-d",ORIGIN+"/32","-j","MASQUERADE"]
    try:
        for n in (C,T):
            run("ip","netns","add",n);ns(n,"ip","link","set","lo","up")
        run("ip","link","set",PEER,"netns",C);moved=True
        ns(C,"ip","addr","replace","198.18.30.2/24","dev",PEER)
        ns(C,"ip","link","set",PEER,"up")
        run("ip","link","add",EXIT,"type","veth","peer","name","wbd030app")
        run("ip","addr","add","198.18.31.1/24","dev",EXIT);run("ip","link","set",EXIT,"up")
        run("ip","link","set","wbd030app","netns",T)
        ns(T,"ip","addr","add",ORIGIN+"/24","dev","wbd030app");ns(T,"ip","link","set","wbd030app","up")
        ns(T,"ip","route","add","10.66.0.0/15","via","198.18.31.1")
        for rule in rules:
            run("iptables","-I","FORWARD","1",*rule);installed.append(rule)
        run("iptables","-t","nat","-A","POSTROUTING",*nat_rule);nat=True
        for port in ("44130","44131"):
            ns(C,"iptables","-A","OUTPUT","-o",PEER,"-p","tcp","--sport",port,"--tcp-flags","RST","RST","-j","DROP")
        pw=out/"password";pw.write_text("fixture-only-plan030\n");pw.chmod(0o600)
        for arm in ("A","B"):
            case=out/arm;case.mkdir()
            source_port="44130" if arm=="A" else "44131"
            client=h.spawn(C,case/"client.log","env","LD_LIBRARY_PATH="+str(root),root/"wbd-v4-client",
                           "--raw-interface",PEER,"--local-ip","198.18.30.2","--local-port",source_port,
                           "--peer-ip","198.18.30.1","--peer-port","443","--tun-name",CTUN,
                           "--server-name","wbd.example.test","--route-key-hex-file","/var/lib/wbd-next/route-key.hex",
                           "--tls-ca-pem","/var/lib/wbd-next/server.crt","--tls-verify-server",
                           "--username","alice","--password-file",pw,"--auto-ip",
                           "--installation-id-file",case/"install","--mode","normal","--record-cipher",p.CIPHERS[arm])
            h.until(client,lambda:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in p.log(client))
            p.cipher_receipts(client,"client",arm)
            data=json.loads(ns(C,"ip","-j","-4","addr","show","dev",CTUN))[0]
            lease=next(a["local"] for a in data["addr_info"] if a["family"]=="inet")
            ns(C,"ip","route","replace","10.66.0.0/15","dev",CTUN)
            ns(C,"ip","route","replace",ORIGIN+"/32","dev",CTUN)
            route=ns(C,"ip","-4","route","get",GW,"from",lease);assert "dev "+CTUN in route,route
            ping=ns(C,"ping","-4","-n","-I",lease,"-c","6","-i","0.2","-W","1",GW)
            assert re.search(r"6 packets transmitted, 6 received",ping),ping
            print("H3416_INSTALLED_GATEWAY_PASS "+json.dumps({"cipher":p.CIPHERS[arm],"lease":lease,"ping":ping}),flush=True)
            try:
                exact=exchange(case,lambda *a:p.nsargs(T,*a),lambda *a:p.nsargs(C,*a),str,lease,ORIGIN,"198.18.31.1",data["mtu"])
            except Exception:
                for f in (case/"outer-client-app.log",case/"outer-server-app.log"):
                    if f.exists():print(f.name+": "+f.read_text(errors="replace")[-2000:],flush=True)
                raise
            stop=p.stop_product(client,"client",C,CTUN)
            row={"cipher":p.CIPHERS[arm],"lease":lease,"route":route,"ping":ping,"forwarded":exact,"stop":stop}
            results.append(row)
            print("H3416_INSTALLED_GATEWAY_AND_FORWARD_PASS "+json.dumps({"cipher":row["cipher"],"lease":lease,"ping":ping}),flush=True)
        p.save(out/"result.json",results)
    finally:
        if client and client.poll() is None:h.stop(client)
        if nat:unchecked("iptables","-t","nat","-D","POSTROUTING",*nat_rule)
        for rule in reversed(installed):unchecked("iptables","-D","FORWARD",*rule)
        unchecked("ip","link","del",EXIT)
        if moved:
            run("ip","netns","exec",C,"ip","link","set",PEER,"netns","1")
            run("ip","addr","replace","198.18.30.2/24","dev",PEER);run("ip","link","set",PEER,"up")
        for n in (C,T):unchecked("ip","netns","del",n)

if __name__=="__main__":
    main()
