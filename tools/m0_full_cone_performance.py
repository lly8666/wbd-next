"""Hosted same-runner A/B/C performance of the qualified IPv4 UDP NAT owners."""
import argparse
from contextlib import ExitStack
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import tempfile
import time
import traceback

from m0_dual_outer_lifecycle import C, S, PORT, V4, SERVER_TUN, CLIENT_TUN, START, END
from m0_dual_outer_lifecycle import event, exact_stop, log
from m0_dual_outer_matrix import tunnel
from m0_dual_tcp_lane_smoke import ROOT, ns, run, save, until
from m0_full_cone_backends import APPLIED, STOP, Backend, tool
from m0_full_cone_lifecycle import INNER_PORT, PEERS, PUBLIC, SPACES, USERS, Endpoint
from m0_full_cone_lifecycle import hosted, mapped, names, owned_cleanup, queues, reply
from m0_full_cone_lifecycle import spawn_service, start_subscriber, state, topology
from m0_full_cone_perf_load import measure
from m0_outer_listen_linux import keys, private_file

PRODUCT = "4504949b3d98637e4d0a82bd9eb8434469201912"
ARMS = {"a": "masquerade", "b": "nftables", "c": "iptables-nft"}
WORKLOADS = ("mixed", "udp-rate")
ORDER = "abccba"
NFQUEUE_PATH = "netfilter/nfnetlink_queue"
NFQUEUE_COLUMNS = ("queue_id", "peer_portid", "pending", "copy_mode", "copy_range",
                   "queue_dropped", "user_dropped", "id_sequence", "reserved")
MASQ_APPLIED = "V4_PUBLIC_SERVER_MASQUERADE_APPLIED"
MASQ_STOP = "V4_PUBLIC_SERVER_MASQUERADE_STOP_DRAINED owned_rule_deleted=1"


class ArmBackend(Backend):
    """Keep the ambient iptables frontend identical; only C loses nft."""
    def __init__(self, variant):
        super().__init__("iptables-nft")
        self.variant = variant

    def service_path(self, secret, without_nfqueue=False):
        assert not without_nfqueue
        env, receipt = super().service_path(secret)
        path = Path(env[0].removeprefix("PATH="))
        target = tool("nft")
        if self.variant != "iptables-nft":
            (path/"nft").symlink_to(target)
        present = shutil.which("nft", path=str(path))
        assert bool(present) == (self.variant != "iptables-nft")
        return env, {**receipt, "nft_present":bool(present), "nft":str(target) if present else None}


def fields(text, marker):
    line, = [line for line in text.splitlines() if marker in line]
    return dict(re.findall(r"([a-z_]+)=([^\s]+)", line))


def parse_nfqueue(text):
    """Columns follow Linux net/netfilter/nfnetlink_queue.c:seq_show."""
    rows = {}
    for line in text.splitlines():
        values = [int(x) for x in line.split()]
        assert len(values)==len(NFQUEUE_COLUMNS),line
        row = dict(zip(NFQUEUE_COLUMNS, values))
        assert row["queue_id"] not in rows
        rows[row["queue_id"]] = row
    return rows


def read_nfqueue(pid):
    return parse_nfqueue((Path(f"/proc/{pid}/net")/NFQUEUE_PATH).read_text())


def queue_socket_inodes(pid):
    # /proc/<pid>/net covers this namespace, not just the process. Intersect
    # with its actual socket FDs before attributing any netlink queue portid.
    p = Path(f"/proc/{pid}")
    inodes = set()
    for fd in (p/"fd").iterdir():
        try:
            target = os.readlink(fd)
        except FileNotFoundError:
            continue
        socket = re.fullmatch(r"socket:\[(\d+)\]",target)
        if socket:
            inodes.add(int(socket[1]))
    owned = {}
    for line in (p/"net"/"netlink").read_text().splitlines()[1:]:
        rec=line.split()
        if int(rec[1])==12 and int(rec[-1]) in inodes:  # NETLINK_NETFILTER
            owned[int(rec[2])] = int(rec[-1])
    return owned


def queue_snapshot(pid, ids):
    if not ids:
        raw = Path(f"/proc/{pid}/net")/NFQUEUE_PATH
        q = parse_nfqueue(raw.read_text()) if raw.exists() else {}
        assert not q,q
        return {}
    q, sockets = read_nfqueue(pid), queue_socket_inodes(pid)
    assert sorted(q)==sorted(ids.values()),(q,ids)
    observed={}
    for role,num in ids.items():
        net=q[num]
        assert net["peer_portid"] in sockets and net["copy_mode"]==2,(net,sockets)
        observed[role]={**net,"server_fd_inode":sockets[net["peer_portid"]]}
    return observed


def delta(before, after):
    assert before.keys()==after.keys()
    out={}
    for name, start in before.items():
        end=after[name]
        for idfield in ("queue_id","peer_portid","server_fd_inode","copy_mode","copy_range"):
            assert start[idfield]==end[idfield],(name,idfield,start,end)
        out[name]={item:end[item]-start[item] for item in ("id_sequence","queue_dropped","user_dropped")}
        assert min(out[name].values())>=0,(name,out)
        out[name]["pending_before"]=start["pending"]
        out[name]["pending_after"]=end["pending"]
    return out


def queue_id(rule):
    number, = re.findall(r" --queue-num (\d+)(?: |$)",rule)
    return int(number)


def nat_policy(backend, server, live):
    text = log(server)
    fq=[line for line in text.splitlines() if APPLIED in line]
    names = {x["table"]["name"] for x in live["nft"] if "table" in x and x["table"]["family"]=="ip"}
    rule, = [line for line in live["nat"] if "-j MASQUERADE" in line]
    assert "wbd-v4-" in rule and (("! -p udp " in rule)==(backend.variant!="masquerade")),rule
    assert live["forwarding"]=="1" and fields(text,MASQ_APPLIED)["kernel_readback"]=="1",live
    if backend.variant=="masquerade":
        assert not fq and not queues(live) and not any(n.startswith("wbd_fc_") for n in names),live
        backend.expect_disabled(live)
        return None, {}, {"backend":"masquerade","legacy_rule":rule,"full_cone_applied":False}
    receipt=fields(text,APPLIED)
    table=receipt["table"]
    assert re.fullmatch(r"wbd_fc_[0-9a-f]+",table) and receipt["backend"]==backend.variant and receipt["kernel_readback"]=="1",receipt
    if backend.variant=="nftables":
        owned, = queues(live)
        q, = (e["queue"]["num"] for e in owned["expr"] if "queue" in e)
        assert receipt["dataplane"]=="kernel" and owned["table"]==table and owned["chain"]=="allocate" and table in names,owned
        backend.expect_disabled(live)
        ids={"first_mapping":int(q)}
    else:
        assert receipt["dataplane"]=="nfqueue_userspace" and table not in names,receipt
        evidence=backend.owned_iptables(live,table,PUBLIC)
        q, = evidence["security"]["queue_rules"]
        ids={"outbound":queue_id(q), "inbound":queue_id(q)+1}
    return table,ids,{"full_cone_applied":True,"receipt":receipt,"legacy_non_udp_rule":rule}


def first_flow(out, client_lease, backend, table, queue_ids, server, read_q):
    first=read_q()
    row={}
    with ExitStack() as apps:
        client=Endpoint(apps,out,"witness-client",C,client_lease,INNER_PORT)
        same=Endpoint(apps,out,"witness-origin",*PEERS[0])
        new=Endpoint(apps,out,"witness-new-origin",*PEERS[1])
        public=mapped(client,same,row,"first")
        reply(same,client,public,True)
        cold=read_q()
        assert mapped(client,same,row,"reused")==public,row
        reply(same,client,public,True)
        stable=read_q()
        reply(new,client,public,table is not None)
    row.update(stable_public_tuple=public,new_peer_accepted=table is not None,
               nfqueue_cold_delta=delta(first,cold),nfqueue_repeat_delta=delta(cold,stable))
    if backend.variant=="nftables":
        assert row["nfqueue_cold_delta"]["first_mapping"]["id_sequence"]==1,row
        assert row["nfqueue_repeat_delta"]["first_mapping"]["id_sequence"]==0,row
        row["kernel_map"]=json.loads(ns(S,"nft","-j","list","set","ip",table,"active"))
    elif backend.variant=="iptables-nft":
        for edge in queue_ids:
            assert row["nfqueue_cold_delta"][edge]["id_sequence"]>0,row
            assert row["nfqueue_repeat_delta"][edge]["id_sequence"]>0,row
        evidence=backend.owned_iptables(state(backend),table,PUBLIC,mapped=public)
        q, = (rule for rule in evidence["raw"]["queue_rules"] if f" --dport {public[1]} " in rule)
        assert queue_id(q)==queue_ids["inbound"],(q,queue_ids)
        row["kernel_map"]=evidence
    assert server.poll() is None
    return row


def l4_live(proc):
    rows=[l for l in log(proc).splitlines() if all(term in l for term in
          ("WBD_M0_ARCH_L4 active=1", "tx_only=1", "actual_zerocopy=0", "routed=1"))]
    row,=rows
    return row


def l4_stopped(proc):
    matches=re.findall(r"WBD_M0_ARCH_L4_STOP published=(\d+) completed=(\d+) full=(\d+) kicks=(\d+) pending=(\d+)",
                       log(proc))
    item,=matches
    row=dict(zip(("published","completed","full","kicks","pending"),map(int,item)))
    assert row["published"]==row["completed"]>0 and row["pending"]==0,row
    return row


def session(out, name, workload, row):
    backend=ArmBackend(ARMS[name])
    with topology(), ExitStack() as owners:
        secret=Path(owners.enter_context(tempfile.TemporaryDirectory()))
        keys(secret)
        for user in USERS:
            private_file(secret/user,os.urandom(24).hex())
        # Materialize the same stock xtables-nft compatibility tables in all
        # arms before taking the clean baseline. A detached capability probe
        # removes its own rule and chain; it leaves only the distro's empty
        # base tables. Do not relax the exact post-Stop rule/queue comparison.
        row["ambient_netfilter_capability"]=backend.capability()
        before=state(backend)
        server,prefix,revision,control,_,receipt=spawn_service(
            owners,out,secret,"owned",False if name=="a" else None,None,backend)
        row["service_tools"]=receipt
        until(server,lambda:control.is_socket() and event(log(server),START,PUBLIC))
        client,client_lease=start_subscriber(owners,out,secret,"owned",C,0,server)
        managed=json.loads(ns(S,*prefix,"clients","--json","--socket",control))
        assert managed["state"]=="ready" and managed["config_revision"]==revision
        assert managed["listen_endpoints"]==[PUBLIC+":"+PORT] and [x["remote_ip"] for x in managed["clients"]]==[V4[C]],managed
        row["controlled_path"]={"origin":PEERS[0][1],"client_lease":client_lease,"public":PUBLIC,
                                "server_tun":tunnel(S,SERVER_TUN),"client_tun":tunnel(C,CLIENT_TUN),
                                "client_l4":l4_live(client),"server_l4":l4_live(server)}
        table, ids, row["nat"] = nat_policy(backend,server,state(backend))
        read_q=lambda:queue_snapshot(server.pid,ids)
        row["preflight"]=first_flow(out,client_lease,backend,table,ids,server,read_q)
        row["nfqueue"]={"owner_queue_ids":ids,"before_workload":read_q()}
        n,ip,_=PEERS[0]
        def sample(phase):
            snapshot=read_q()
            row["nfqueue"][phase]=snapshot
            return snapshot
        row["workload"]=measure(out,C,client_lease,n,ip,workload,sample=sample,
                                egress_ip=PUBLIC,product_pids={"server":server.pid,"client":client.pid})
        warm,finish=(row["nfqueue"][phase] for phase in ("warm","finish"))
        cold=delta(row["nfqueue"]["before_workload"],warm)
        steady=delta(warm,finish)
        row["nfqueue"].update(warmup_delta=cold,workload_delta=steady)
        if name=="b":
            assert cold["first_mapping"]["id_sequence"]>=2 and steady["first_mapping"]["id_sequence"]==0,(cold,steady)
        if name=="c":
            assert all(steady[k]["id_sequence"]>0 for k in ("outbound","inbound")),steady
        row["stop"]={"client":exact_stop(client,C,CLIENT_TUN),"server":exact_stop(server,S,SERVER_TUN)}
        row["stop"]["l4"]={"client":l4_stopped(client),"server":l4_stopped(server)}
        txt=log(server)
        assert "V4_PUBLIC_SERVER_FULL_CONE_QUEUE_FAILED" not in txt,txt[-3000:]
        assert MASQ_STOP in txt and any("result=PASS" in l for l in txt.splitlines() if END in l and PUBLIC in l)
        assert not control.exists() and not list(secret.glob("wbd-next-roster-*"))
        if name!="a":
            drain=fields(txt,STOP)
            assert drain["owned_table_deleted"]=="1" and drain["backend"]==ARMS[name],drain
            row["stop"]["nat"]=drain
        else:
            assert STOP not in txt
        after=state(backend)
        backend.expect_disabled(after)
        owned_cleanup(before,after)
        left=ns(S,"sh","-c",f"if test -f /proc/net/{NFQUEUE_PATH}; then cat /proc/net/{NFQUEUE_PATH}; fi")
        assert not parse_nfqueue(left),left
        row["stop"]["owned_nat_and_queues_absent"]=True
    assert not names().intersection(SPACES)
    row["netns_removed"]=True


def main(workloads):
    hosted()
    source,harness=os.environ["WBD_PRODUCT_SOURCE"],os.environ["GITHUB_SHA"]
    assert source==PRODUCT and harness==run("git","rev-parse","HEAD").strip()
    manifest=json.loads((ROOT/"manifest.json").read_text())
    assert manifest["architecture"]==platform.machine()=="x86_64" and manifest["source_sha"]==source,manifest
    for name in ("wbd-v4-client","wbd-v4-server","libwbd_engine.so"):
        assert hashlib.sha256((ROOT/name).read_bytes()).hexdigest()==manifest["sha256"][name]
    root=Path(os.environ.get("DUAL_TCP_OUT","full-cone-perf")).resolve()
    root.mkdir(parents=True,exist_ok=True)
    result={"status":"INCOMPLETE","source":source,"harness":harness,"sha256":manifest["sha256"],
            "architecture":manifest["architecture"],"run":os.environ["GITHUB_RUN_ID"],
            "job":os.environ.get("GITHUB_JOB"),"kernel":run("uname","-r").strip(),
            "runner_allowed_cpus":sorted(os.sched_getaffinity(0)),
            "fixture_nat":False,"ambient_nat_frontend":"iptables-nft","same_runner_per_workload":True,
            "order":list(ORDER),"trials":{}}
    for workload in workloads:
        rows=result["trials"][workload]=[]
        for index,name in enumerate(ORDER,1):
            relative=Path(workload)/f"{index:02}-{name}"
            out=root/relative
            out.mkdir(parents=True)
            row={"status":"INCOMPLETE","out":str(relative),"arm":name,"treatment":ARMS[name],
                 "start_utc":datetime.now(timezone.utc).isoformat(),"block":1+(index>3)}
            rows.append(row)
            start=time.monotonic()
            try:
                session(out,name,workload,row)
                row["status"]="PASS"
            except Exception as exc:
                row.update(status="INVALID",error=repr(exc)[-3500:])
                traceback.print_exc()
            finally:
                row["wall_seconds"]=time.monotonic()-start
                save(out/"result.json",row)
                save(root/"result.json",result)
    result["status"]="PASS" if all(row["status"]=="PASS" for rows in result["trials"].values() for row in rows) else "INVALID"
    result["offer_check"]={}
    for workload,rows in result["trials"].items():
        arms=[r["workload"]["udp_bulk"] for r in rows if r["status"]=="PASS"]
        pps=[a["offered_packets_per_second"] for a in arms if a["offered_packets_per_second"]]
        spread=max(pps)/min(pps)-1 if pps else None
        result["offer_check"][workload]={"offered_pps":pps,"relative_spread":spread,
            "all_six_targets_qualified":len(arms)==6 and all(a["offer_qualified"] for a in arms),
            "all_six_offers_within_5_percent":len(pps)==6 and spread<=.05}
    save(root/"result.json",result)
    if result["status"]!="PASS":
        raise RuntimeError(f"incomplete A/B/C trial: see {root/'result.json'}")


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--workload",choices=WORKLOADS)
    args=parser.parse_args()
    main((args.workload,) if args.workload else WORKLOADS)
