#!/usr/bin/env python3
"""H3414: actual Linux dual-end log capture/rotation and owned Stop."""
import hashlib
import json
import os
from pathlib import Path
import platform
import secrets
import subprocess
import tempfile

import h3412_xor_real_perf as p
from m0_outer_business import exchange

h=p.h
O=Path(os.environ.get("H3414_OUT","h3414-evidence")).resolve()
ROOT=Path("linux-plan029-public-bundle").resolve()
LIMIT=4*1024*1024
SITE="h3414-log.example.test"
ORIGIN="198.18.77.2"


def seed(path,role):
    marker=("H3414_PREVIOUS_TAIL_"+role+"\n").encode()
    # Migrate a real existing oversized file; after startup both current
    # and previous must be within the hard cap and preserve the recent tail.
    path.write_bytes(b"x"*(LIMIT+512-len(marker))+marker)
    return marker


def caps(path,marker):
    old=Path(str(path)+".previous")
    assert path.is_file() and old.is_file(),(path,old)
    size_now,size_previous=path.stat().st_size,old.stat().st_size
    assert size_now<=LIMIT and size_previous<=LIMIT,(size_now,size_previous)
    with old.open("rb") as f:
        f.seek(-len(marker),os.SEEK_END)
        tail=f.read()
    assert tail==marker,(path,tail)
    return {
        "current_bytes":size_now,"previous_bytes":size_previous,
        "combined_bytes":size_now+size_previous,"previous_tail_preserved":True,
        "cap_bytes_each":LIMIT,
    }


def main():
    assert os.environ["GITHUB_ACTIONS"]=="true" and os.geteuid()==0
    O.mkdir(parents=True,exist_ok=True)
    h.O=O
    p.SECONDS=8
    manifest=json.loads((ROOT/"manifest.json").read_text())
    assert manifest["source_sha"]==os.environ["GITHUB_SHA"]
    assert manifest["architecture"]==platform.machine() and manifest["production_release"] is True
    assert manifest["test_probe_exports"] is False
    for name,digest in manifest["sha256"].items():
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest()==digest,name
    row=dict(source=os.environ["GITHUB_SHA"],architecture=platform.machine(),status="INCOMPLETE")
    client=server=None
    cpath,spath=O/"client.log",O/"server.log"
    ctail,stail=seed(cpath,"client"),seed(spath,"server")
    try:
        p.make_topology()
        h.ns(h.T,"tc","qdisc","replace","dev","app0","root","fq")
        with tempfile.TemporaryDirectory(prefix="h3414-keys-") as tmp:
            k=Path(tmp);password=secrets.token_hex(16)
            for name,value in (("password",password),("users.json",json.dumps({"bench":password})),
                             ("route-key.hex",secrets.token_hex(32))):
                f=k/name;f.write_text(value+"\n");f.chmod(0o600)
            h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes",
                  "-keyout",str(k/"key.pem"),"-out",str(k/"cert.pem"),"-subj","/CN="+SITE,
                  "-addext","subjectAltName=DNS:"+SITE)
            (k/"key.pem").chmod(0o600)
            common=["--raw-interface","wan0","--server-name",SITE,"--route-key-hex-file",k/"route-key.hex",
                    "--mode","normal","--outer-mtu","1460"]
            env=["env","LD_LIBRARY_PATH="+str(ROOT)]
            server=h.spawn(h.S,O/"server.console",*env,ROOT/"wbd-v4-server",*common,
                         "--local-ip","10.248.82.2","--local-port","443",
                         "--tun-name","wbds0","--tun-ipv4","10.66.0.1/24","--lease-pool","10.66.0.128/25",
                         "--users-file",k/"users.json","--tls-cert",k/"cert.pem","--tls-key",k/"key.pem",
                         "--log-file",spath)
            server.fixture_log=spath
            h.until(server,lambda:"V4_PUBLIC_MULTI_SERVER_READY role=server" in p.log(server))
            client=h.spawn(h.C,O/"client.console",*env,ROOT/"wbd-v4-client",*common,
                         "--local-ip","10.248.81.2","--local-port","44100",
                         "--peer-ip","10.248.82.2","--peer-port","443","--tun-name","wbdc0",
                         "--username","bench","--password-file",k/"password","--auto-ip",
                         "--installation-id-file",k/"install","--tls-ca-pem",k/"cert.pem","--tls-verify-server",
                         "--record-cipher","xor-obfs","--log-file",cpath)
            client.fixture_log=cpath
            h.until(client,lambda:"V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client" in p.log(client))
            h.until(server,lambda:"V4_PUBLIC_MULTI_SESSION_READY role=server" in p.log(server))
            row["cipher_receipts"]={r:p.cipher_receipts(q,r,"B") for r,q in (("client",client),("server",server))}
            row["ready_caps"]={"client":caps(cpath,ctail),"server":caps(spath,stail)}
            # Evidence of both original Go logger and native Rust direct
            # descriptors in the same app-owned log (not console output).
            for role,proc in (("client",client),("server",server)):
                log=p.log(proc)
                assert "WBD_DUAL_RUST_TCP_SELECTED role="+role in log,role
                assert "WBD_DUAL_RUST_TCP_OWNER_START" in log,role
                assert "WBD_DUAL_RUST_TCP_OWNER_START" not in (O/(role+".console")).read_text(),role
            tun=json.loads(h.ns(h.C,"ip","-j","-4","addr","show","dev","wbdc0"))[0]
            lease=next(q["local"] for q in tun["addr_info"] if q["family"]=="inet")
            h.ns(h.C,"ip","route","replace",ORIGIN+"/32","dev","wbdc0")
            assert "dev wbdc0" in h.ns(h.C,"ip","route","get",ORIGIN)
            row["exact_business"]=exchange(O,lambda *a:p.nsargs(h.T,*a),lambda *a:p.nsargs(h.C,*a),
                                     str,lease,ORIGIN,"198.18.77.1",tun["mtu"])
            # Genuine business pressure + concurrent short echo on the logged
            # product; this is functional, not a CPU A/B claim.
            row["tcp_down"]=p.workload(O/"tcp-down",client,server,"tcp","down",100)
            row["udp_up"]=p.workload(O/"udp-up",client,server,"udp","up",100)
            row["owned_stop"]={"client":p.stop_product(client,"client",h.C,"wbdc0"),
                                "server":p.stop_product(server,"server",h.S,"wbds0")}
            row["final_caps"]={"client":caps(cpath,ctail),"server":caps(spath,stail)}
            for role in ("client","server"):
                log=(O/(role+".log")).read_text()
                assert "WBD_DUAL_RUST_TCP_OWNER_STOP" in log and "reader_joined=1" in log,role
                assert "WBD_LOG_FILE_DRAIN_TIMEOUT" not in (O/(role+".console")).read_text(),role
            row["status"]="PASS_SCOPED"
    except Exception as e:
        row["error"]=repr(e)
        raise
    finally:
        for q in (client,server):
            if q and q.poll() is None:
                h.stop(q)
        for n in reversed(h.N):
            subprocess.run(["ip","netns","del",n],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        # Test-only filler, not part of the evidence archive. The actual caps
        # and preserved markers above were observed while files existed.
        for path in (cpath,spath):
            old=Path(str(path)+".previous")
            if old.exists():
                old.unlink()
        p.save(O/"result.json",row)
        print("H3414_LOG_CAP_RESULT "+json.dumps({k:v for k,v in row.items()
         if k not in ("exact_business","tcp_down","udp_up")}),flush=True)


if __name__=="__main__":
    main()
