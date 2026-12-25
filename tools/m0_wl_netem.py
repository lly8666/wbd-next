#!/usr/bin/env python3
"""Owned Linux kernel tc/IFB wiring for one real two-OS WL-N0 scenario.

Runs *inside the actual WSL2 Ubuntu guest*, never an application-level
impairment. Every changed kernel object is a unique owned object; foreign
qdiscs and interfaces are not overwritten. tc -s counters are evidence,
not proof of application latency without endpoint measurements.
"""
import json
import os
import pathlib
import subprocess
import sys
import time
from m0_wl_impairment_profile import get_profile, ingress_ports_for_mode

action, directory = sys.argv[1:3]
candidate_failure=action=="arm-candidate-failure"
if candidate_failure:action="arm"
profile_name = sys.argv[3] if len(sys.argv)>3 else "n0"
scenario_path = sys.argv[4] if len(sys.argv)>4 else None
profile = get_profile(profile_name, side="windows", configfile=scenario_path)
egress_profile = get_profile(profile_name, side="linux", configfile=scenario_path)
if profile_name == "v2":
    from m0_wl_perf_v2_config import read_scenario
    ingress_ports = ingress_ports_for_mode(read_scenario(scenario_path)["public_mode"])
else:
    # Timed Windows shared-manual Normal and Game4 use one real server port.
    ingress_ports = (443,)
out = pathlib.Path(directory)
out.mkdir(parents=True, exist_ok=True)
owner = out / "wl-n0-netem-owned.json"
iface = "ifbwlm0"

def call(*cmd, checked=True):
    p = subprocess.run(cmd, text=True, stdout=subprocess.PIPE,
                       stderr=subprocess.PIPE, timeout=18)
    if checked and p.returncode:
        raise RuntimeError(f"{' '.join(cmd)} exit={p.returncode} {p.stderr[-350:]}")
    return {"rc": p.returncode, "stdout": p.stdout[-12000:], "stderr": p.stderr[-350:]}

def probe():
    return {
        "source": os.environ.get("GITHUB_SHA"),
        "eth0": json.loads(call("tc", "-s", "-j", "qdisc", "show", "dev", "eth0")["stdout"] or "[]"),
        "ifb": json.loads(call("tc", "-s", "-j", "qdisc", "show", "dev", iface, checked=False)["stdout"] or "[]"),
        "ingress_filters": call("tc", "-s", "filter", "show", "dev", "eth0", "ingress", checked=False)["stdout"],
        "utc": time.time(),
    }

def persist(state):
    owner.write_text(json.dumps(state, indent=2) + "\n")

def clean():
    if not owner.exists():
        print("WL_N0_KERNEL_NETEM_NO_OWNED_STATE", flush=True)
        return
    state = json.loads(owner.read_text())
    if state.get("owner") != "M0-WL-N0-ETH0-IFB" or state.get("interface") != iface:
        raise RuntimeError("refusing foreign netem state")
    errors = []
    # Delete only exact owned handle/ifb. Keep state if any cleanup failed.
    if state.get("ingress"):
        r = call("tc", "qdisc", "del", "dev", "eth0", "clsact", checked=False) if state.get("candidate_failure") else call("tc", "qdisc", "del", "dev", "eth0", "handle", "ffff:", "ingress", checked=False)
        if r["rc"]: errors.append("owned ingress removal: " + r["stderr"])
        else: state["ingress"] = False
    if state.get("egress"):
        r = call("tc", "qdisc", "del", "dev", "eth0", "root", checked=False)
        if r["rc"]: errors.append("owned egress removal: " + r["stderr"])
        else: state["egress"] = False
    if state.get("ifb_created"):
        r = call("ip", "link", "del", iface, checked=False)
        if r["rc"]: errors.append("owned ifb removal: " + r["stderr"])
        else: state["ifb_created"] = False
    persist(state)
    if errors: raise RuntimeError("; ".join(errors))
    owner.unlink()
    print("WL_N0_KERNEL_NETEM_ALL_OWNED_RESOURCES_REMOVED", flush=True)

if action == "arm":
    if owner.exists():
        raise RuntimeError("refusing preexisting netem ownership")
    # 'noqueue' or a simple default root is replaceable, but NEVER a foreign
    # configured netem/prio/tbf/HTB policy on the real test interface.
    existing = json.loads(call("tc", "-j", "qdisc", "show", "dev", "eth0")["stdout"])
    if any(x.get("kind") not in ("noqueue", "pfifo_fast", "fq_codel", "mq") and
           x.get("parent") in ("root", None) for x in existing):
        raise RuntimeError("foreign eth0 root qdisc; refuse overwrite: " + repr(existing))
    ingress = call("tc", "qdisc", "show", "dev", "eth0")["stdout"]
    if "ffff:" in ingress:
        raise RuntimeError("foreign eth0 ingress; refuse overwrite")
    # Existing IFB is not ours; no implicit rm.
    if call("ip", "link", "show", iface, checked=False)["rc"] == 0:
        raise RuntimeError("foreign ifb device name exists")
    state = {"owner": "M0-WL-N0-ETH0-IFB", "interface": iface,
             "profile": profile_name, "egress": False, "ingress": False, "ifb_created": False,
             "stage_index": 0, "ingress_ports": list(ingress_ports), "candidate_failure":candidate_failure}
    persist(state)
    try:
        call("ip", "link", "add", iface, "type", "ifb")
        state["ifb_created"] = True; persist(state)
        call("ip", "link", "set", iface, "up")
        def native_netem(d):
            args=["netem","delay",f'{d["delay_ms"]}ms']
            args += (["loss","gemodel","7.10714%","25%","90%","0.1%"] if d.get("ge20") else ["loss",f'{d["loss_pct"]}%'])
            args += ["limit",str(d.get("limit",32768))]
            if d["tc_mbit"] is not None:
                args += ["rate",f'{d["tc_mbit"]}mbit']
            return args
        call("tc", "qdisc", "add", "dev", iface, "root", "handle", "10:", *native_netem(profile))
        call("tc", "qdisc", "add", "dev", "eth0", "root", "handle", "20:", *native_netem(egress_profile))
        state["egress"] = True; persist(state)
        if candidate_failure:
            call("tc","qdisc","add","dev","eth0","clsact")
        else:
            call("tc", "qdisc", "add", "dev", "eth0", "handle", "ffff:", "ingress")
        state["ingress"] = True; persist(state)
        # Genuine Game2/4 cold TLS uses 2/4 distinct original server
        # destination ports. Impair all lanes, but never unrelated traffic.
        for order, port in enumerate(ingress_ports, 1):
            call("tc", "filter", "add", "dev", "eth0", *(["ingress"] if candidate_failure else ["parent","ffff:"]),
                 "protocol", "ip", "prio", str(order), "u32",
                 "match", "ip", "protocol", "6", "0xff",
                 "match", "ip", "dport", str(port), "0xffff",
                 "action", "mirred", "egress", "redirect", "dev", iface)
        if candidate_failure:
            # Drop only cold SYNACKs, not established data.
            call("tc","filter","add","dev","eth0","egress","protocol","ip","pref","10","flower","ip_proto","tcp","src_port","443","tcp_flags","0x12/0x12","action","drop")
        snapshot = probe()
        root = [x for x in snapshot["eth0"] if x.get("kind") == "netem"]
        incoming = [x for x in snapshot["ifb"] if x.get("kind") == "netem"]
        if len(root) != 1 or len(incoming) != 1 or snapshot["ingress_filters"].count("mirred") < len(ingress_ports):
            raise RuntimeError("real tc netem root/IFB/ingress readback incomplete")
        snapshot["ingress_ports"] = list(ingress_ports)
        snapshot["declared_profile"] = profile_name
        snapshot["requested_kernel_profile"] = profile
        snapshot["requested_linux_egress_profile"] = egress_profile
        (out / "wl-n0-netem-before.json").write_text(json.dumps(snapshot, indent=2) + "\n")
        marker=("WL_H3218_GENUINE_KERNEL_GE20_UP50_DOWN250_RTT100_CONFIGURED" if profile_name=="h3217-up50-ge20" else "WL_ROTATION_GENUINE_KERNEL_200MS_LOSS0_BOTH_DIRECTIONS_CONFIGURED" if profile_name=="rotation-400ms-loss0"
                else "WL_N0_GENUINE_KERNEL_300MS_BOTH_DIRECTIONS_CONFIGURED" if profile_name=="n0"
                else "WL_V2_GENUINE_KERNEL_BIDIRECTIONAL_SCENE_CONFIGURED" if profile_name=="v2"
                else "WL_P200_GENUINE_KERNEL_200MS_30PCT_250MBIT_BOTH_DIRECTIONS_CONFIGURED")
        print(marker,flush=True)
    except Exception:
        clean()
        raise
elif action=="candidate-release":
    state=json.loads(owner.read_text())
    assert state.get("candidate_failure") and state.get("owner")=="M0-WL-N0-ETH0-IFB"
    rows=json.loads(call("tc","-s","-j","filter","show","dev","eth0","egress")["stdout"])
    (out/"windows-timer-candidate-drop.json").write_text(json.dumps(rows,indent=2))
    call("tc","filter","del","dev","eth0","egress","protocol","ip","pref","10")
    print("REAL_CANDIDATE_SYNACK_BLOCK_RELEASED",flush=True)
elif action in ("blackhole", "recover"):
    # Touch only the qdiscs we created via arm; no host-global policy edit.
    if profile_name!="v2" or not scenario_path or not owner.exists():
        raise RuntimeError("WL_B_BLACKHOLE_UNOWNED")
    from m0_wl_perf_v2_config import read_scenario
    case=read_scenario(scenario_path)
    if case.get("lifecycle_blackhole_s") not in (20,105,106):
        raise RuntimeError("WL_B_BLACKHOLE_WRONG_SCENARIO")
    unilateral=(case.get("lifecycle_blackhole_s")==105 and
                case.get("lifecycle_blackhole_direction")=="windows_to_linux")
    if case.get("lifecycle_blackhole_s")==105 and not unilateral:
        raise RuntimeError("WL_B_UNILATERAL_DIRECTION_REQUIRED")
    state=json.loads(owner.read_text())
    if state.get("owner")!="M0-WL-N0-ETH0-IFB" or state.get("interface")!=iface or state.get("profile")!="v2":
        raise RuntimeError("WL_B_BLACKHOLE_FOREIGN_OWNER")
    for device,handle,side in ((iface,"10:","windows_to_linux"),("eth0","20:","linux_to_windows")):
        # The one-way branch must not modify the Linux->Windows eth0
        # qdisc; only the existing IFB capture of original Windows->443.
        if unilateral and side!="windows_to_linux":continue
        rows=json.loads(call("tc","-j","qdisc","show","dev",device)["stdout"] or "[]")
        if not any(row.get("kind")=="netem" and row.get("handle")==handle for row in rows):
            raise RuntimeError("WL_B_BLACKHOLE_NO_OWNED_QDISC")
        p=case[side]
        args=["netem","delay",f'{p["delay_ms"]}ms',
              "loss","100%" if action=="blackhole" else f'{p["loss_pct"]}%',"limit","32768"]
        if p["tc_rate_mbps"] is not None:args+=["rate",f'{p["tc_rate_mbps"]}mbit']
        call("tc","qdisc","change","dev",device,"root","handle",handle,*args)
    (out/("wl-v2-b-"+action+".json")).write_text(json.dumps(probe(),indent=2)+"\n")
    what=("BLACKHOLE_WINDOWS_TO_LINUX_IFB" if action=="blackhole"
          else "RESTORED_WINDOWS_TO_LINUX_IFB") if unilateral else (
          "BLACKHOLE_BOTH" if action=="blackhole" else "RESTORED_BOTH")
    print("WL_B_REAL_TC_"+what,flush=True)
elif action == "burst":
    # Only the two M0-owned original tc qdiscs, one WSL monotonic pulse.
    if profile_name!="v2" or not scenario_path or not owner.exists() or len(sys.argv)!=6:
        raise RuntimeError("WL_C_BURST_NEEDS_OWNED_V2")
    from m0_wl_perf_v2_config import read_scenario
    case=read_scenario(scenario_path)
    pulses=case.get("kernel_loss_bursts")
    if not pulses or not sys.argv[5].isdigit():
        raise RuntimeError("WL_C_BURST_WRONG_SOURCE_SCENE")
    index=int(sys.argv[5])
    state=json.loads(owner.read_text())
    if (state.get("owner")!="M0-WL-N0-ETH0-IFB" or
        state.get("interface")!=iface or state.get("profile")!="v2" or
        index!=state.get("burst_index",0) or not 0<=index<len(pulses)):
        raise RuntimeError("WL_C_BURST_FOREIGN_OR_REPEATED")
    for device,handle in ((iface,"10:"),("eth0","20:")):
        rows=json.loads(call("tc","-j","qdisc","show","dev",device)["stdout"] or "[]")
        if not any(row.get("kind")=="netem" and row.get("handle")==handle for row in rows):
            raise RuntimeError("WL_C_BURST_MISSING_NATIVE_TC")
    entered=None
    try:
        for device,handle,side in ((iface,"10:","windows_to_linux"),("eth0","20:","linux_to_windows")):
            p=case[side]
            args=["netem","delay",f'{p["delay_ms"]}ms',"loss","100%","limit","32768"]
            if p["tc_rate_mbps"] is not None:args+=["rate",f'{p["tc_rate_mbps"]}mbit']
            call("tc","qdisc","change","dev",device,"root","handle",handle,*args)
        entered=time.monotonic_ns()
        time.sleep(pulses[index]["duration_ms"]/1000.0)
    finally:
        # Guaranteed original tc recovery; outer test finally still removes all leases.
        for device,handle,side in ((iface,"10:","windows_to_linux"),("eth0","20:","linux_to_windows")):
            p=case[side]
            args=["netem","delay",f'{p["delay_ms"]}ms',
                  "loss",f'{p["loss_pct"]}%',"limit","32768"]
            if p["tc_rate_mbps"] is not None:args+=["rate",f'{p["tc_rate_mbps"]}mbit']
            call("tc","qdisc","change","dev",device,"root","handle",handle,*args)
    observed_ms=round((time.monotonic_ns()-entered)/1e6,3)
    state["burst_index"]=index+1
    persist(state)
    readback=probe()
    readback["source_scenario_sha256"]=case["scenario_sha256"]
    readback["requested_duration_ms"]=pulses[index]["duration_ms"]
    readback["min_bilateral_100pct_active_ms"]=observed_ms
    (out/f"wl-v2-burst-{index:02}.json").write_text(json.dumps(readback,indent=2)+"\n")
    print("WL_V2_BURST_PULSE_MEASURED "+json.dumps({
        "index":index,"scheduled_s":pulses[index]["start_s"],
        "requested_duration_ms":pulses[index]["duration_ms"],
        "min_bilateral_100pct_active_ms":observed_ms,
        "scenario_sha256":case["scenario_sha256"]}),flush=True)
elif action == "stage":
    # In-place kernel qdisc change ONLY for the M0-owned WSL2 eth0/IFB.
    # No application shim, no link recreation, no new process or reboot.
    if profile_name != "v2" or not scenario_path or not owner.exists() or len(sys.argv)!=6:
        raise RuntimeError("WL_V2_STAGE_REQUIRES_OWNED_SOURCE_SCENARIO")
    from m0_wl_perf_v2_config import read_scenario
    source=read_scenario(scenario_path)
    phases=source.get("impairment_stages")
    if not phases or not sys.argv[5].isdigit():
        raise RuntimeError("WL_V2_STAGE_NO_VALID_AUTO_PHASE")
    index=int(sys.argv[5])
    state=json.loads(owner.read_text())
    if state.get("owner")!="M0-WL-N0-ETH0-IFB" or state.get("interface")!=iface or state.get("profile")!="v2":
        raise RuntimeError("WL_V2_STAGE_FOREIGN_KERNEL_OWNER")
    if not 1<=index<len(phases) or index!=state.get("stage_index",0)+1:
        raise RuntimeError("WL_V2_STAGE_OUT_OF_ORDER")
    # Verify the same owned qdisc handles exist before modifying either.
    for device,handle in ((iface,"10:"),("eth0","20:")):
        current=json.loads(call("tc","-j","qdisc","show","dev",device)["stdout"] or "[]")
        if not any(row.get("kind")=="netem" and row.get("handle")==handle for row in current):
            raise RuntimeError("WL_V2_STAGE_OWNED_QDISC_MISSING_"+device)
    phase=phases[index]
    for device,handle,direction,original in (
        (iface,"10:","windows_to_linux",profile),
        ("eth0","20:","linux_to_windows",egress_profile)):
        item=phase[direction]
        flags=["netem","delay",f'{item["delay_ms"]}ms',
               "loss",f'{item["loss_pct"]}%',"limit","32768"]
        if original["tc_mbit"] is not None:
            flags+=["rate",f'{original["tc_mbit"]}mbit']
        call("tc","qdisc","change","dev",device,"root","handle",handle,*flags)
    state["stage_index"]=index
    persist(state)
    readback=probe()
    readback["stage_index"]=index
    readback["source_scenario_sha256"]=source["scenario_sha256"]
    readback["requested_kernel_stage"]=phase
    (out/f"wl-v2-kernel-stage-{index:02}.json").write_text(json.dumps(readback,indent=2)+"\n")
    print("WL_V2_OWNED_KERNEL_STAGE_APPLIED "+json.dumps({
        "index":index,"scheduled_at_s":phase["start_s"],
        "scenario_sha256":source["scenario_sha256"],"readback":"REAL_ETH0_IFB_TC_QDISC"}),flush=True)
elif action == "snapshot":
    if not owner.exists(): raise RuntimeError("no owned netem state for readback")
    if json.loads(owner.read_text()).get("profile") != profile_name: raise RuntimeError("impairment profile mismatch")
    snapshot = probe()
    (out / "wl-n0-netem-after.json").write_text(json.dumps(snapshot, indent=2) + "\n")
    print("WL_N0_GENUINE_KERNEL_TC_STATS_CAPTURED", flush=True)
elif action == "cleanup":
    clean()
else:
    raise SystemExit("expected arm/snapshot/cleanup")
