"""Exact original Linux peer and private application origin.
Host-only fixture ownership; ordinary stock AVD is optional; no guest-root path.
The peer itself is an unmodified, source-locked production build.
"""
import argparse, hashlib, json, os, secrets, signal, socket, subprocess, sys, tempfile
from contextlib import ExitStack, contextmanager
from dataclasses import dataclass
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/"tools"))
from m0_android_root_fixture import (wire,owned_dhcp,host,ns,no_previous,guest,adb,call,run,wait_for,
                                    BRIDGE,TAP,ISOLATED_WIRED_TAP,SERVER,ORIGIN,SERVER4,CLIENT4,ORIGIN4)
from m0_android_root_business import (rst,terminate,SERVER_TUN,LEASES,PORT,UDP,TCP,detach_flags,data)
from m0_outer_listen_linux import NAME as TLS_NAME,keys
from play_fixture import play_emulator,identity,snapshot

PRODUCT="f331a891593953a43bf372c6ae3057174a416f69"
LEGACY="a7a82db31fe736ffedee330795a3234d358f1984"
ISA="c387163fcbca62701d646149564c550c78a4f985"
READY="V4_PUBLIC_MULTI_SERVER_READY"

def checked_bundle(bundle):
    bundle=bundle.resolve();m=json.loads((bundle/"manifest.json").read_text())
    assert m["source_sha"]==PRODUCT and m["original_go_sha"]==LEGACY and m["isa_l_source"]==ISA,m
    assert m["architecture"]=="x86_64" and m["production_release"] is True and m["test_probe_exports"] is False,m
    for name in ("wbd-v4-server","libwbd_engine.so"):
        assert hashlib.sha256((bundle/name).read_bytes()).hexdigest()==m["sha256"][name],name
    return m

def server_state():
    # Read only; no product-owned routes/rules are repaired by the harness.
    return {"links":sorted(x["ifname"] for x in json.loads(ns(SERVER,"ip","-j","link"))),
            "ip4_routes":sorted(ns(SERVER,"ip","-4","route","show").splitlines()),
            "ip4_forward":ns(SERVER,"sysctl","-n","net.ipv4.ip_forward").strip(),
            "iptables":{t:ns(SERVER,"iptables","-t",t,"-S").splitlines() for t in ("filter","nat","mangle","raw")},
            "ip6tables":{t:ns(SERVER,"ip6tables","-t",t,"-S").splitlines() for t in ("filter","nat","mangle","raw")}}

@dataclass
class Session:
    private:Path
    bundle:Path
    out:Path
    process:subprocess.Popen
    # Ephemeral credential files are passed to the caller only inside the
    # same context; never upload or print their content.
    def client_parameters(self):
        return {"peer_ip":SERVER4,"peer_port":PORT,"tls_server_name":TLS_NAME,
                "username":"bench","password_file":self.private/"password",
                "route_key_file":self.private/"route-key.hex","tls_ca_file":self.private/"cert.pem",
                "tls_verify_server":True,"profile":"normal/off",
                "origin_ip":ORIGIN4,"origin_udp_port":UDP,"origin_tcp_port":TCP,
                "lease_pool":LEASES,"gateway":"10.66.0.1/24"}
    @contextmanager
    def origin(self,salt,mtu,tag="origin"):
        # Reuse original application endpoint, activated only immediately
        # before business; its finite timeout is not a client-readiness gate.
        assert 0<=salt<192 and 47<=mtu<=1472
        log=self.out/(tag+".log")
        with log.open("w") as f,subprocess.Popen(["sudo","-n","ip","netns","exec",ORIGIN,
            sys.executable,"-u",str(ROOT/"tools/m0_android_root_business.py"),"business",str(salt),str(mtu)],
            stdout=f,stderr=subprocess.STDOUT) as peer:
            try:
                wait_for(lambda:peer.poll() is None and "ANDROID_OWNED_ORIGIN_BOUND" in log.read_text(),8,"original private origin did not bind")
                yield peer
            finally:
                terminate(peer)

@contextmanager
def original_peer(out,bundle,rec):
    rec["bundle"]=checked_bundle(bundle);bundle=bundle.resolve()
    rec["server_before"]=server_state()
    assert SERVER_TUN not in rec["server_before"]["links"]
    with tempfile.TemporaryDirectory(prefix="h3440-private-session-") as td:
        private=Path(td);keys(private)
        try:
            # Reuse the pre-existing exact private namespace fixture rule;
            # no guest or global host policy is changed.
            with rst(4), (out/"linux-server.log").open("w") as f:
                rec["server_with_fixture"]=server_state()
                family,mode,fec,flags=detach_flags("normal4")
                assert family==4 and mode=="normal" and fec=="off"
                args=["sudo","-n","ip","netns","exec",SERVER,
                      "env","LD_LIBRARY_PATH="+str(bundle),str(bundle/"wbd-v4-server"),
                      "--raw-interface","wan0","--local-ip",SERVER4,"--local-port",str(PORT),
                      "--tun-name",SERVER_TUN,"--tun-ipv4","10.66.0.1/24","--lease-pool",LEASES,
                      "--route-key-hex-file",str(private/"route-key.hex"),"--users-file",str(private/"users.json"),
                      "--tls-cert",str(private/"cert.pem"),"--tls-key",str(private/"key.pem"),
                      "--server-name",TLS_NAME,*flags]
                proc=subprocess.Popen(args,stdout=f,stderr=subprocess.STDOUT)
                try:
                    def ready():
                        if proc.poll() is not None:raise RuntimeError("original peer exited before READY")
                        return READY in (out/"linux-server.log").read_text()
                    wait_for(ready,25,"original Normal Off peer never READY")
                    rec["server_ready_marker"]=READY
                    rec["server_active"]=server_state()
                    rec["server_tun"]=json.loads(ns(SERVER,"ip","-j","addr","show","dev",SERVER_TUN))
                    assert SERVER_TUN in rec["server_active"]["links"]
                    rec["server_profile"]="normal/off"
                    rec["record_cipher"]="original default, no override"
                    sess=Session(private,bundle,out,proc)
                    rec["public_test_parameters"]={k:str(v) for k,v in sess.client_parameters().items() if not k.endswith("_file")}
                    yield sess
                finally:
                    terminate(proc)
                    rec["server_exit"]=proc.poll()
                    rec["server_after_stop_before_fixture_rule_removal"]=server_state()
        finally:
            rec["server_after"]=server_state()
    rec["private_session_removed"]=not private.exists()
    rec["server_tun_removed"]=SERVER_TUN not in rec["server_after"]["links"]
    rec["server_policy_restored"]=rec["server_before"]==rec["server_after"]
    assert rec["server_exit"]==0 and rec["server_tun_removed"] and rec["server_policy_restored"] and rec["private_session_removed"],rec

@contextmanager
def stock_network(out,rec,with_avd=True):
    try:
        with ExitStack() as owned:
            owned.enter_context(wire("wifi"))
            lease=owned.enter_context(owned_dhcp(out))
            rec["host_peer_routes"]=json.loads(ns(SERVER,"ip","-j","route","show"))
            assert not any(x.get("dst")=="default" for x in rec["host_peer_routes"])
            if with_avd:
                owned.enter_context(play_emulator(out))
                rec["stock_identity"]=identity()
                wait_for(lambda:lease.is_file() and CLIENT4 in lease.read_text() and CLIENT4 in guest("ip","-4","addr","show","dev","wlan0"),50,"owned stock Play Wi-Fi lease absent")
                rec["stock_wifi_lease"]=lease.read_text()
                snapshot(out,"stock-before")
            try:yield
            finally:
                if with_avd:snapshot(out,"stock-after")
    finally:
        rec["host_links_removed"]=all(no_previous(n) for n in (BRIDGE,TAP,ISOLATED_WIRED_TAP,"m0droids0","m0droido0"))
        rec["host_namespaces_removed"]=not {SERVER,ORIGIN}.intersection(l.split()[0] for l in host("ip","netns","list").splitlines() if l)
        assert rec["host_links_removed"] and rec["host_namespaces_removed"]

def origin_local_control(out,salt,mtu):
    # Ordinary sockets from the private *server namespace*, never through
    # WBD: this verifies only the reused application origin contract.
    code="""import hashlib,socket,sys
salt,mtu=map(int,sys.argv[1:])
def data(n,s):return bytes((i*17+i//251+s)&255 for i in range(n))
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as u:
 u.settimeout(4)
 for i,n in enumerate((47,512,987,mtu)):
  u.sendto(data(n,salt+i),('198.19.79.2',45911));b,p=u.recvfrom(2048);assert b==data(n,salt+32+i)
with socket.create_connection(('198.19.79.2',45912),4) as s:
 s.sendall(data(65573,salt+64));s.shutdown(socket.SHUT_WR);b=b''
 while True:
  x=s.recv(32768)
  if not x:break
  b+=x
 assert b==data(131101,salt+96)
print('ORDINARY_PRIVATE_ORIGIN_CONTROL_PASS')
"""
    r=ns(SERVER,sys.executable,"-c",code,str(salt),str(mtu),timeout=20)
    (out/"origin-local-control.txt").write_text(r)
    assert "ORDINARY_PRIVATE_ORIGIN_CONTROL_PASS" in r

def main():
    ap=argparse.ArgumentParser();ap.add_argument("--out",type=Path,required=True);ap.add_argument("--bundle",type=Path,required=True);ap.add_argument("--stock-avd",action="store_true");a=ap.parse_args();out=a.out.resolve();out.mkdir(parents=True,exist_ok=True)
    assert os.environ.get("GITHUB_ACTIONS")=="true" and os.environ.get("RUNNER_ENVIRONMENT")=="github-hosted" and os.environ.get("GITHUB_REF")=="refs/heads/experiment/h3440-android16-original-peer-fixture" and os.environ.get("GITHUB_EVENT_NAME")=="push"
    rec={"product_source":PRODUCT,"harness_source":os.environ["GITHUB_SHA"],"scope":"original server READY/Stop and private origin control only","rootless_client":"NOT_RUN","wbd_business":"NOT_RUN","status":"INCOMPLETE"}
    try:
        with stock_network(out,rec,a.stock_avd):
            with original_peer(out,a.bundle,rec) as session:
                salt=secrets.randbelow(192);mtu=1200
                with session.origin(salt,mtu,"origin-local") as endpoint:
                    origin_local_control(out,salt,mtu)
                    assert endpoint.wait(timeout=12)==0
                    rec["origin_local_control"]="PASS_ORDINARY_NOT_WBD"
                rec["origin_result"]=json.loads((out/"origin-local.log").read_text().splitlines()[-1])
        rec["status"]="PASS_SERVER_FIXTURE_ONLY"
    except Exception as exc:
        rec["error"]=repr(exc);raise
    finally:
        (out/"result.json").write_text(json.dumps(rec,indent=2)+"\n");print(json.dumps(rec,indent=2))
if __name__=="__main__":main()
