"""Owned GitHub-hosted IPv4 UDP NAT acceptance. No fixture NAT or real peers."""
import argparse
from contextlib import ExitStack, contextmanager
import hashlib
from ipaddress import ip_address, ip_network
import json
import os
from pathlib import Path
import platform
import re
import secrets
import select
import socket
import subprocess
import sys
import tempfile
import time

from m0_dual_outer_lifecycle import C, U, R, S, V4, PORT, TLS_NAME, SUBNET, CLIENT_TUN, SERVER_TUN
from m0_dual_outer_lifecycle import cmd, event, log, START, END, client_ready, exact_stop, wait_for
from m0_dual_outer_matrix import address, veth, tunnel
from m0_dual_tcp_lane_smoke import ROOT, ns, run, spawn, stop, until, save
from m0_outer_business import exchange
from m0_outer_listen_linux import keys, private_file
from m0_full_cone_backends import APPLIED, STOP, BACKENDS, GUARD_PORT, LOCAL_PORT, NFQUEUE_PROC, Backend, queue_sample

PEERS = tuple((f"wbd-cone-site-{k}", f"198.19.{100+i}.2", 46400+i)
              for i,k in enumerate("abc",1))
SPACES = (C, U, R, S, *(p[0] for p in PEERS))
PUBLIC = V4[S]
INNER_PORT = 46300
NEG_SITE_IP = PEERS[2][1].rsplit(".",1)[0]+".3"
NEG_SITE_PORT, REOPEN_SITE_PORT = 46430, 46431
USERS = ("bench-a", "bench-b")
DEEP_IDLE_SECONDS = 130
# JSON and the management CLI command are separate explicit inputs. None
# means omit, not a false value or an equivalent positive CLI spelling.
MANAGED_CASES = (
    ("json-disabled", False, None, False),
    ("serve-false-over-json-true", True, False, False),
    ("default-enabled", None, None, True),
)


def hosted():
    assert os.environ.get("GITHUB_ACTIONS") == "true" and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
    ref=os.environ.get("GITHUB_REF")
    if ref == "refs/heads/experiment/m0-full-cone-eif-recheck":
        assert os.environ["GITHUB_WORKFLOW_REF"] == "lly8666/wbd-next/.github/workflows/qa-m0-full-cone-eif.yml@"+ref
        assert os.environ["WBD_H3057_EIF_POLICY"] == "1"
        assert os.environ["WBD_PRODUCT_SOURCE"] == os.environ["GITHUB_SHA"]
    else:
        assert ref == "refs/heads/experiment/m0-dual-rust-tcp"


def names():
    return {line.split()[0] for line in run("ip", "netns", "list").splitlines() if line.split()}


@contextmanager
def topology():
    assert not names().intersection(SPACES), "refuse to reuse an existing namespace"
    with ExitStack() as remove:
        for n in SPACES:
            run("ip", "netns", "add", n)
            remove.callback(run, "ip", "netns", "del", n)
            ns(n, "ip", "link", "set", "lo", "up")
        for n, router, ip in ((C, "rc0", V4[C]),(U, "ru0", V4[U]),(S, "rs0",PUBLIC)):
            veth((n,"wan0"),(R,router))
            address(n,"wan0",4,ip)
            address(R,router,4,V4[router])
        for ix,(n,ip,_) in enumerate(PEERS):
            gate = ip.rsplit(".",1)[0]+".1"
            link = f"roe{ix}"
            veth((n,"site0"),(R,link))
            address(n,"site0",4,ip)
            address(R,link,4,gate)
            ns(n,"ip","-4","route","add",PUBLIC+"/32","via",gate,"dev","site0")
            ns(S,"ip","-4","route","add",ip+"/32","via",V4["rs0"],"dev","wan0")
        address(PEERS[2][0],"site0",4,NEG_SITE_IP)
        ns(S,"ip","-4","route","add",NEG_SITE_IP+"/32","via",V4["rs0"],"dev","wan0")
        ns(R,"sysctl","-qw","net.ipv4.ip_forward=1")
        ns(S,"sysctl","-qw","net.ipv4.ip_forward=0")
        for n, edge in ((C,"rc0"),(U,"ru0")):
            ns(n,"ip","-4","route","add",PUBLIC+"/32","via",V4[edge],"dev","wan0")
            ns(S,"ip","-4","route","add",V4[n]+"/32","via",V4["rs0"],"dev","wan0")
            # Same scoped production-handshake control as the existing lifecycle.
            ns(n,"iptables","-A","OUTPUT","-o","wan0","-s",V4[n],"-d",PUBLIC,"-p","tcp",
               "--dport",PORT,"--tcp-flags","RST","RST","-j","DROP")
        assert all(not ns(n,"ip","-4","route","show","default").strip() for n in SPACES)
        yield


def readiness():
    check = subprocess.run(cmd(S,"nft","--check","-f","-"), text=True, capture_output=True, timeout=12,
        input=("table ip wbd_fixture_probe {\n"
               " chain probe {\n"
               "  type filter hook forward priority 0; policy accept;\n"
               "  ip protocol udp queue num 41970\n"
               " }\n"
               "}\n"))
    if check.returncode:
        raise RuntimeError("CAPABILITY_UNAVAILABLE IPv4 nftables NFQUEUE: "+check.stderr[-800:])
    return {"kernel":run("uname","-r").strip(),"nft":ns(S,"nft","--version").strip(),
            "conntrack":ns(S,"conntrack","--version").strip(),"nfqueue_check_rc":check.returncode}


def state(backend):
    return {**backend.snapshots(),
            "forwarding":ns(S,"sysctl","-n","net.ipv4.ip_forward").strip(),
            "nft":json.loads(ns(S,"nft","-j","list","ruleset"))["nftables"]}


def queues(snap):
    def has(v):
        if isinstance(v,dict): return "queue" in v or any(map(has,v.values()))
        if isinstance(v,list): return any(map(has,v))
        return False
    return [item["rule"] for item in snap["nft"] if "rule" in item and has(item["rule"])]


def owned_cleanup(before,after):
    for key in before.keys()-{"nft"}:
        assert before[key]==after[key], (key,before[key],after[key])
    def names(p):
        return {(o["table"]["family"],o["table"]["name"]) for o in p["nft"] if "table" in o}
    earlier,later=names(before),names(after)
    added=later-earlier
    # iptables-nft lazily materializes empty kernel compatibility tables on
    # first insertion. Their policies/rule lists were compared above. Never
    # accept a remaining owned table or any rule/set/map in a new scaffold.
    assert earlier<=later and added<={("ip","nat"),("ip","filter")} and not queues(after), (earlier,later,queues(after))
    for item in after["nft"]:
        for kind, obj in item.items():
            if isinstance(obj,dict) and (obj.get("family"),obj.get("table")) in added:
                assert kind=="chain", (kind,obj)


def spawn_service(owners,out,secret,label,json_full_cone,cli_full_cone,backend,without_nfqueue=False,deny_queue=False):
    config,control=secret/(label+".json"),secret/(label+".sock")
    # The existing managed auto listener has exact owned endpoint/Stop
    # readbacks. The fixture exposes only one eligible IPv4 WAN address.
    data={"raw-interface":"wan0","server-name":TLS_NAME,
          "tun-name":SERVER_TUN,"lease-pool":SUBNET,"route-key-hex-file":str(secret/"route-key.hex"),
          "tls-cert":str(secret/"cert.pem"),"tls-key":str(secret/"key.pem"),
          "users":[{"username":u,"password":(secret/u).read_text().strip()} for u in USERS]}
    if json_full_cone is not None:
        data["full-cone"]=json_full_cone
    private_file(config,json.dumps(data))
    written=config.read_bytes()
    override=[] if cli_full_cone is None else [f"--full-cone={str(cli_full_cone).lower()}"]
    env,receipt=backend.service_path(secret,without_nfqueue)
    if deny_queue:
        assert backend.netlink_arm and not backend.xt
        receipt["socket_fault_profile"]="nfqueue"
    prefix=["env","-u","NOTIFY_SOCKET","TMPDIR="+str(secret),"LD_LIBRARY_PATH="+str(ROOT),*env,
            *backend.launch(ROOT/"wbd-v4-server",deny_queue=deny_queue),"--manage"]
    server=spawn(S,out/(label+"-server.log"),*prefix,"serve","--config",config,"--socket",control,*override)
    owners.callback(stop,server)
    return server,prefix,cfg_revision(written),control,config,receipt


def kernel_no_full_cone(snap):
    assert not any(obj["table"]["name"].startswith("wbd_fc_") for obj in snap["nft"]
                   if "table" in obj),snap


def empty_nfqueue():
    return not ns(S,"sh","-c",f"if test -f {NFQUEUE_PROC}; then cat {NFQUEUE_PROC}; fi").strip()


def require_unavailable(out,secret,backend,row):
    before=state(backend)
    kernel_no_full_cone(before)
    direct_negative=backend.selected=="nft-netlink"
    if direct_negative:
        row["target_probe"]=backend.probe(deny_queue=True)
    else:
        env,receipt=backend.service_path(secret,True)
        row["target_probe"]=backend.deny_capability(env)
    with ExitStack() as owners:
        server,_,_,ctl,_,receipt=spawn_service(owners,out,secret,"missing-nfqueue",None,None,backend,
                                               without_nfqueue=not direct_negative,deny_queue=direct_negative)
        row["service_tools"]=receipt
        rc=server.wait(timeout=20)
        text=log(server)
        assert rc!=0 and "Full Cone UDP is enabled" in text and "--full-cone=false" in text,(rc,text[-2000:])
        assert APPLIED not in text and START not in text and not ctl.exists(),text[-2000:]
        if direct_negative:
            assert ("NFQUEUE" in text or "nfnetlink_queue" in text) and "protocol not supported" in text.lower(),text[-2000:]
        assert SERVER_TUN not in {x["ifname"] for x in json.loads(ns(S,"ip","-j","link"))}
        assert not list(secret.glob("wbd-next-roster-*"))
    after=state(backend)
    kernel_no_full_cone(after)
    owned_cleanup(before,after)
    if backend.netlink_arm:
        assert empty_nfqueue(),"unavailable arm left a live NFQUEUE owner"
    row.update(exit=rc,applied=False,ready=False,owned_state_restored=True)


def guarded_and_local(out,apps,label,backend,clients,public_tuple,reject):
    before=backend.guard_counter()
    policy_src=Endpoint(apps,out,label+"-guard-peer",PEERS[2][0],PEERS[2][1],GUARD_PORT)
    denied=reject(policy_src,clients,public_tuple)
    after=backend.guard_counter()
    assert after-before==1,(before,after,denied)
    local=Endpoint(apps,out,label+"-unrelated-local-udp",S,PUBLIC,LOCAL_PORT)
    direct=Endpoint(apps,out,label+"-unrelated-peer-udp",PEERS[2][0],NEG_SITE_IP,LOCAL_PORT)
    sent,returned=new_nonce(),new_nonce()
    direct.send(local.address,sent)
    local.expect(direct.address,sent)
    local.send(direct.address,returned)
    direct.expect(local.address,returned)
    return {"existing_forward_rule":{**denied,"packet_counter_before":before,"packet_counter_after":after},
            "unrelated_local_udp":{"endpoint":local.address,"peer":direct.address,"bidirectional_hash":
                [hashlib.sha256(bytes.fromhex(v)).hexdigest() for v in (sent,returned)]}}



def stateful_filter_ab(out, apps, label, clients, peer_a, mapping, reject):
    table="wbd_eif_fixture_stateful"
    rule=(f'table ip {table} {{\n'
          ' chain forward { type filter hook forward priority 0; policy accept;\n'
          f'  iifname "wan0" oifname "{SERVER_TUN}" ip saddr {NEG_SITE_IP} '
          f'ip daddr {clients[0].address[0]} udp dport {clients[0].address[1]} '
          'ct state new counter drop\n }\n}\n')
    src=Endpoint(apps,out,label+"-eif-stateful-peer",PEERS[2][0],NEG_SITE_IP,REOPEN_SITE_PORT)
    subprocess.run(cmd(S,"nft","-f","-"),input=rule,text=True,check=True,timeout=12)
    try:
        reply(peer_a,clients[0],mapping,True)
        denied=reject(src,clients,mapping)
        guarded=json.loads(ns(S,"nft","-j","list","chain","ip",table,"forward"))["nftables"]
        counters=[expr["counter"]["packets"] for item in guarded for expr in item.get("rule",{}).get("expr",[]) if "counter" in expr]
        assert counters==[1],(denied,counters)
    finally:
        ns(S,"nft","delete","table","ip",table)
    reply(src,clients[0],mapping,True)
    clients[1].quiet()
    return {"existing_peer_passed_under_policy":True,"new_peer_dropped_after_reverse_translation":denied,
            "forward_ct_state_new_drop_hits":counters[0],"same_new_peer_passed_without_fixture_policy":True,
            "mapping_unchanged":mapping}


def cfg_revision(data):
    return hashlib.sha256(data).hexdigest()


def start_subscriber(owners,out,secret,label,n,ix,server):
    user=USERS[ix]
    port=44100+ix
    p=spawn(n,out/f"{label}-client-{ix}.log","env","LD_LIBRARY_PATH="+str(ROOT),ROOT/"wbd-v4-client",
        "--raw-interface","wan0","--server-name",TLS_NAME,"--route-key-hex-file",secret/"route-key.hex",
        "--peer-ip",PUBLIC,"--peer-port",PORT,"--local-port",str(port),"--tun-name",CLIENT_TUN,
        "--username",user,"--password-file",secret/user,"--auto-ip",
        "--installation-id-file",secret/(user+".install"),"--tls-ca-pem",secret/"cert.pem","--tls-verify-server")
    owners.callback(stop,p)
    client_ready(p,server,V4[n],PUBLIC,port)
    for ip in (*(p[1] for p in PEERS),NEG_SITE_IP):
        ns(n,"ip","-4","route","replace",ip+"/32","dev",CLIENT_TUN)
    return p,tunnel(n,CLIENT_TUN)["ip"]


def socket_actor(ip,port):
    hosted()
    with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
        s.bind((ip,int(port)))
        print(json.dumps(s.getsockname()),flush=True)
        for line in sys.stdin:
            action,data = json.loads(line)
            if action=="send":
                dst,body=data
                body=bytes.fromhex(body)
                assert s.sendto(body,tuple(dst))==len(body)
                reply=True
            else:
                assert action=="receive"
                s.settimeout(float(data))
                try:
                    buf,src=s.recvfrom(2048)
                    reply={"from":src,"data":buf.hex()}
                except socket.timeout:
                    reply=None
            print(json.dumps(reply),flush=True)


class Endpoint:
    def __init__(self,stack,out,scope,n,ip,port):
        with (out/(scope+".log")).open("w") as err:
            self.p=subprocess.Popen(cmd(n,sys.executable,"-u",Path(__file__).resolve(),"udp",ip,str(port)),
                                    stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=err,text=True)
        stack.callback(self.close)
        assert self.read()==[ip,port]
        self.address=[ip,port]

    def close(self):
        if self.p.stdin:
            self.p.stdin.close()
        try:
            self.p.wait(timeout=3)
        except subprocess.TimeoutExpired:
            self.p.kill()
            self.p.wait(timeout=3)
        if self.p.stdout:
            self.p.stdout.close()

    def read(self):
        assert select.select([self.p.stdout],[],[],5)[0], "business actor IPC timed out"
        data=self.p.stdout.readline()
        assert data, f"business actor exited rc={self.p.poll()}"
        return json.loads(data)

    def rpc(self,kind,val):
        self.p.stdin.write(json.dumps([kind,val])+"\n")
        self.p.stdin.flush()
        return self.read()

    def send(self,dest,nonce):
        assert self.rpc("send",[dest,nonce]) is True

    def expect(self,src,nonce):
        assert (reply:=self.rpc("receive",2))=={"from":src,"data":nonce},reply

    def quiet(self):
        assert (unwanted:=self.rpc("receive",.65)) is None,unwanted


def new_nonce():
    return secrets.token_hex(48)


def mapped(src,dst,row,label):
    nonce=new_nonce()
    src.send(dst.address,nonce)
    reply=dst.rpc("receive",2)
    assert reply and reply["data"]==nonce and reply["from"][0]==PUBLIC,(label,reply)
    row.setdefault("outbound",{})[label]={"outside_peer":dst.address,"public":reply["from"],
                                        "nonce_sha256":hashlib.sha256(bytes.fromhex(nonce)).hexdigest()}
    return reply["from"]


def reply(src,to,nat,expected):
    nonce=new_nonce()
    src.send(nat,nonce)
    if expected:
        to.expect(src.address,nonce)
    else:
        to.quiet()


@contextmanager
def ingress(out,label):
    path=out/(label+"-wan-ingress.log")
    with path.open("w") as f:
        # Header-only runner fixture proof for rejected datagrams, no packet content.
        p=subprocess.Popen(cmd(S,"tcpdump","-l","-nn","--immediate-mode","-i","wan0",
                              "udp and (src host "+PEERS[2][1]+" or src host "+NEG_SITE_IP+")"),
                           stdout=f,stderr=subprocess.STDOUT)
        try:
            until(p,lambda:"listening on" in path.read_text())
            def reject(src,clients,nat):
                needle=f"{src.address[0]}.{src.address[1]} > {nat[0]}.{nat[1]}:"
                prev=path.read_text().count(needle)
                src.send(nat,new_nonce())
                wait_for(lambda:path.read_text().count(needle)>prev,"negative datagram did not reach server wan0",3)
                for c in clients:c.quiet()
                return {"public":nat,"from":src.address,"wan_ingress_observed":True,"delivered":False}
            yield reject
        finally:
            stop(p)


def core(clients,peers,negative,active,reject,row,sample=None):
    c1,c2=clients
    a,b,c=peers
    # No TCP or UDP application has yet created a mapping for this port.
    row["unmapped_before_first_outbound"]=reject(negative,clients,[PUBLIC,INNER_PORT])
    if sample: sample("before_first")
    p1=mapped(c1,a,row,"client1_a")
    if sample: sample("first")
    p1b=mapped(c1,b,row,"client1_b")
    reply(a,c1,p1,True)
    reply(b,c1,p1b,True)
    if sample: sample("existing_tuple_other_destination")
    p2=mapped(c2,a,row,"client2_a")
    if sample: sample("second_lease")
    assert c1.address[1]==c2.address[1] and p1!=p2,(c1.address,c2.address,p1,p2)
    if active:
        assert p1==p1b,(p1,p1b)
        reply(c,c1,p1,True)
        c2.quiet()
        reply(c,c2,p2,True)
        c1.quiet()
    else:
        row["unknown_peer_rejected"]=[reject(c,clients,p) for p in (p1,p2)]
    if sample: sample("new_peer_reply")
    row["endpoint_independent_mapping"]=p1==p1b
    row["unknown_third_source_delivered"]=active
    row["no_cross_client_delivery"]=True
    return p1


def session(out,secret,label,json_full_cone,cli_full_cone,active,row,backend,old_mapping=None,deep=False):
    row["entry"]={"json_full_cone":json_full_cone,"serve_full_cone":cli_full_cone,
                  "json_key_present":json_full_cone is not None,"expected_full_cone":active}
    before=state(backend)
    if backend.netlink_arm:
        kernel_no_full_cone(before)
    assert not any("MASQUERADE" in l for l in before["nat"]) and not queues(before),before
    backend.expect_disabled(before)
    with ExitStack() as owners:
        server,prefix,revision,ctl,config,receipt=spawn_service(owners,out,secret,label,json_full_cone,cli_full_cone,backend)
        row["service_tools"]=receipt
        if backend.netlink_arm:
            row["process_socket_profile"]=backend.probe()
        initial=config.read_bytes()
        until(server,lambda:ctl.is_socket() and event(log(server),START,PUBLIC))
        assert config.read_bytes()==initial and cfg_revision(initial)==revision,"serve must not rewrite JSON"
        p1,a=start_subscriber(owners,out,secret,label,C,0,server)
        p2,b=start_subscriber(owners,out,secret,label,U,1,server)
        assert a!=b and all(ip_address(x) in ip_network(SUBNET) for x in (a,b)),(a,b)
        managed=json.loads(ns(S,*prefix,"clients","--json","--socket",ctl))
        assert managed["state"]=="ready" and managed["config_revision"]==revision
        assert managed["listen_endpoints"]==[PUBLIC+":"+PORT],managed
        assert sorted(c["remote_ip"] for c in managed["clients"])==sorted([V4[C],V4[U]])
        row["managed"]={"active":active,"leases":[a,b],"revision":managed["config_revision"]}
        live=state(backend)
        applied=[line for line in log(server).splitlines() if APPLIED in line]
        table_names={t["table"]["name"] for t in live["nft"] if "table" in t and t["table"]["family"]=="ip"}
        assert live["forwarding"]=="1",live
        queue_rules=queues(live)
        sample=None
        if active:
            fields=backend.receipt(applied)
            table=fields["table"]
            assert re.fullmatch(r"wbd_fc_[a-z0-9_]+",table) and fields["kernel_readback"]=="1",applied
            row["owned_table"]=table
            row["backend_receipt"]=fields
            if backend.netlink_arm:
                assert fields["dataplane"]==("nfqueue_userspace" if backend.xt else "kernel"),fields
                assert {n for n in table_names if n.startswith("wbd_fc_")}==({table} if not backend.xt else set()),live
            if backend.xt:
                assert not any(n.startswith("wbd_fc_") for n in table_names), live
                row["kernel_owned_iptables"]=backend.owned_iptables(live,table,PUBLIC)
            else:
                assert table in table_names and queue_rules and all(r["table"]==table for r in queue_rules),(table,live)
                if backend.netlink_arm:
                    alloc, = queue_rules
                    num, = (e["queue"]["num"] for e in alloc["expr"] if "queue" in e)
                    assert alloc["chain"]=="allocate",alloc
                    readbacks=row["allocation_only_nfqueue"]={}
                    def sample(phase):
                        readbacks[phase]=queue_sample(server.pid,int(num))
        else:
            assert not applied and not queue_rules and not any(n.startswith("wbd_fc_") for n in table_names),live
            backend.expect_disabled(live)
        row["kernel_owned_queue_rules"]=queue_rules
        with ExitStack() as apps, ingress(out,label) as reject:
            clients=tuple(Endpoint(apps,out,f"{label}-udp-client-{i}",n,ip,INNER_PORT)
                          for i,(n,ip) in enumerate(((C,a),(U,b))))
            peers=tuple(Endpoint(apps,out,f"{label}-udp-peer-{i}",n,ip,port)
                        for i,(n,ip,port) in enumerate(PEERS))
            # The pre-mapping rejection uses a different IPv4/source port:
            # it cannot seed a kernel flow for the unseen C positive case.
            negative=Endpoint(apps,out,label+"-udp-negative",PEERS[2][0],NEG_SITE_IP,NEG_SITE_PORT)
            if old_mapping is not None:
                row["pre_remap_old_mapping_rejected"]=reject(negative,clients,old_mapping)
            p=core(clients,peers,negative,active,reject,row,sample=sample)
            if sample:
                phases=("before_first","first","existing_tuple_other_destination","second_lease","new_peer_reply")
                values=[readbacks[name]["id_sequence"] for name in phases]
                assert [b-a for a,b in zip(values,values[1:])]==[1,0,1,0],readbacks
                assert len({readbacks[k]["peer_portid"] for k in phases})==1,readbacks
            row["remappable_endpoint"]=p
            if active and backend.selected:
                row.update(guarded_and_local(out,apps,label,backend,clients,p,reject))
            if active and os.environ.get("WBD_H3057_EIF_POLICY")=="1":
                row["stateful_policy_ab"]=stateful_filter_ab(out,apps,label,clients,peers[0],p,reject)
                print("H3057_EIF_STATEFUL_POLICY_AB_PASS",flush=True)
            if active and backend.xt:
                row["active_kernel_mapping"]=backend.owned_iptables(state(backend),table,PUBLIC,mapped=p)
            if deep:
                row["active_before_idle"]=(row["active_kernel_mapping"] if backend.xt else
                                           json.loads(ns(S,"nft","-j","list","set","ip",table,"active")))
                last=time.monotonic()
                while time.monotonic()-last<DEEP_IDLE_SECONDS:
                    assert all(owner.poll() is None for owner in (p1,p2,server))
                    time.sleep(min(5,max(0,DEEP_IDLE_SECONDS-(time.monotonic()-last))))
                row["natural_idle_seconds"]=time.monotonic()-last
                row["active_after_idle"]=(backend.owned_iptables(state(backend),table,PUBLIC,expired=p)
                                          if backend.xt else json.loads(ns(S,"nft","-j","list","set","ip",table,"active")))
                row["expired_mapping_rejected"]=reject(peers[2],clients,p)
                if sample:
                    sample("after_idle_and_denied_expired")
                    assert readbacks["after_idle_and_denied_expired"]["id_sequence"]==readbacks["new_peer_reply"]["id_sequence"],readbacks
                p=mapped(clients[0],peers[0],row,"after_idle_remap")
                fresh=Endpoint(apps,out,label+"-udp-reopen",PEERS[2][0],PEERS[2][1],REOPEN_SITE_PORT)
                reply(fresh,clients[0],p,True)
                clients[1].quiet()
                row["remappable_endpoint"]=p
                if sample:
                    sample("after_remap")
                    assert readbacks["after_remap"]["id_sequence"]==readbacks["after_idle_and_denied_expired"]["id_sequence"]+1,readbacks
                if backend.xt:
                    row["reopened_kernel_mapping"]=backend.owned_iptables(state(backend),table,PUBLIC,mapped=p)
        app=out/(label+"-tcp-regression")
        app.mkdir()
        n,ip,_=PEERS[0]
        client_tun,server_tun=tunnel(C,CLIENT_TUN),tunnel(S,SERVER_TUN)
        assert client_tun["ip"]==a and server_tun["ip"] not in (a,b),(client_tun,server_tun)
        # The default managed server may reserve both family budgets
        # despite there being only one present IPv4 listener. Measure both
        # actual kernel TUN limits before choosing a bidirectional datagram.
        inner=min(client_tun["mtu"],server_tun["mtu"])
        row["tcp_udp_regression_budget"]={"client":client_tun,"server":server_tun,
                                          "near_mtu_ipv4_udp_payload":inner-28}
        row["tcp_udp_regression"]=exchange(app,lambda *a:cmd(n,*a),lambda *a:cmd(C,*a),
                                          str,a,ip,PUBLIC,inner)
        row["stop"]={"clients":[exact_stop(proc,n,CLIENT_TUN) for proc,n in ((p1,C),(p2,U))],
                     "server":exact_stop(server,S,SERVER_TUN)}
        assert any("result=PASS" in l for l in log(server).splitlines() if END in l and PUBLIC in l)
        assert not ctl.exists() and not list(secret.glob("wbd-next-roster-*"))
        if active:
            stopped=backend.receipt([line for line in log(server).splitlines() if STOP in line])
            assert stopped["owned_table_deleted"]=="1",stopped
            row["nat_stop_receipt"]=stopped
        else:
            assert "V4_PUBLIC_SERVER_MASQUERADE_STOP_DRAINED owned_rule_deleted=1" in log(server)
        after=state(backend)
        backend.expect_disabled(after)
        owned_cleanup(before,after)
        row["owned_cleanup"]={"socket_removed":True,"rules_restored":True,"forwarding_restored":True}
        if backend.netlink_arm:
            kernel_no_full_cone(after)
            assert empty_nfqueue(),"Stop left a live NFQUEUE owner"
            row["owned_cleanup"].update(probe_table_absent=True,allocation_queue_closed=True)
    return row["remappable_endpoint"]


def main(deep=False,selected_backend=None):
    hosted()
    product=os.environ["WBD_PRODUCT_SOURCE"]
    assert os.environ["GITHUB_SHA"]==run("git","rev-parse","HEAD").strip()
    manifest=json.loads((ROOT/"manifest.json").read_text())
    assert manifest["source_sha"]==product and manifest["architecture"]==platform.machine() in ("x86_64","aarch64")
    for name in ("wbd-v4-client","wbd-v4-server","libwbd_engine.so"):
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest()==manifest["sha256"][name]
    out=Path(os.environ.get("DUAL_TCP_OUT","full-cone-result")).resolve()
    out.mkdir(exist_ok=True,parents=True)
    result={"status":"INCOMPLETE","source":product,"harness":os.environ["GITHUB_SHA"],"run":os.environ["GITHUB_RUN_ID"],
            "architecture":manifest["architecture"],"sha256":manifest["sha256"],"public_iface":"wan0",
            "fixture_nat":False,"deep":deep,"requested_backend":selected_backend,"arms":{}}
    try:
        backend=Backend(selected_backend)
        if backend.xt or backend.selected=="nft-netlink":
            row=result["arms"].setdefault("missing-nfqueue",{})
            with topology(), ExitStack() as life:
                private=Path(life.enter_context(tempfile.TemporaryDirectory()))
                keys(private)
                for u in USERS:
                    private_file(private/u,secrets.token_hex(24))
                row["clean_kernel_capability"]=backend.capability() if backend.xt else readiness()
                require_unavailable(out,private,backend,row)
        for label,json_value,cli_value,active in MANAGED_CASES:
            row=result["arms"].setdefault(label,{})
            with topology(), ExitStack() as life:
                private=Path(life.enter_context(tempfile.TemporaryDirectory()))
                keys(private)
                for u in USERS:
                    private_file(private/u,secrets.token_hex(24))
                if backend.selected:
                    backend.install_guard(PEERS[2][1])
                if active:
                    row["capability"]=backend.capability() if backend.xt else readiness()
                p=session(out,private,label,json_value,cli_value,active,row,backend,deep=active and deep)
                if active and deep:
                    again=result["arms"].setdefault("default-enabled-restart",{})
                    session(out,private,"default-enabled-restart",json_value,cli_value,True,again,backend,old_mapping=p)
        assert not names().intersection(SPACES)
        result["netns_removed"]=True
        result["status"]="PASS"
    except Exception as e:
        result["error"]=repr(e)[-1800:]
        if str(e).startswith("CAPABILITY_UNAVAILABLE"):
            result["status"]="CAPABILITY_UNAVAILABLE"
        raise
    finally:
        save(out/"result.json",result)
        print("M0_NATIVE_IPV4_FULL_CONE "+json.dumps({k:v for k,v in result.items() if k!="arms"}),flush=True)


if __name__=="__main__":
    if sys.argv[1:] and sys.argv[1]=="udp":
        socket_actor(*sys.argv[2:])
    else:
        cli=argparse.ArgumentParser()
        cli.add_argument("--deep",action="store_true")
        cli.add_argument("--backend",choices=BACKENDS)
        options=cli.parse_args()
        main(options.deep,options.backend)
