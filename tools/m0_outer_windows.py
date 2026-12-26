"""Host and WSL halves of one same-runner Windows native outer smoke."""
from contextlib import ExitStack
from ipaddress import ip_address
import json
import os
from pathlib import Path
import re
from select import select
import subprocess
import sys
import time

from m0_outer_dns import authority
from m0_outer_wire import capture, inner_mtu
from m0_outer_padding import read_pad

HOST6, GUEST6 = "fd42:b0d:81::1", "fd42:b0d:81::2"
GW6, SERVER6 = "fd42:b0d:82::1", "fd42:b0d:82::2"


def ipv6_path(stack, h, router):
    """The hosted guest is an L3 router, never an alias for the server."""
    dev, wan = router.VETH, router.WAN
    for key, value in (("net.ipv6.conf.eth0.disable_ipv6", "0"),
                       ("net.ipv6.conf.all.forwarding", "1")):
        before = h.root("sysctl", "-n", key).stdout.strip()
        if before != value:
            h.root("sysctl", "-qw", f"{key}={value}")
            stack.callback(h.root, "sysctl", "-qw", f"{key}={before}")
    h.root("ip", "-6", "addr", "add", GUEST6+"/64", "dev", "eth0", "nodad")
    stack.callback(h.root, "ip", "-6", "addr", "del", GUEST6+"/64", "dev", "eth0")
    h.root("ip", "netns", "add", h.NODE)
    stack.callback(h.root, "ip", "netns", "del", h.NODE)
    h.root("ip", "link", "add", dev, "type", "veth", "peer", "name", wan, "netns", h.NODE)
    h.root("sysctl", "-qw", f"net.ipv6.conf.{dev}.disable_ipv6=0")
    h.root("ip", "link", "set", dev, "up")
    h.root("ip", "-6", "addr", "add", GW6+"/64", "dev", dev, "nodad")

    def run(*args):
        return h.ns(h.NODE, *args).stdout

    run("sysctl", "-qw", f"net.ipv6.conf.{wan}.disable_ipv6=0")
    run("ip", "link", "set", "lo", "up")
    run("ip", "link", "set", wan, "up")
    run("ip", "-6", "addr", "add", SERVER6+"/64", "dev", wan, "nodad")
    run("ip", "-6", "route", "add", HOST6+"/128", "via", GW6, "dev", wan)
    run("ip6tables", "-A", "OUTPUT", "-o", wan, "-p", "tcp", "-s", SERVER6, "-d", HOST6,
        "--sport", "443", "--tcp-flags", "RST", "RST", "-j", "DROP")
    run("ping", "-6", "-c", "1", "-W", "3", GW6)
    nh, = json.loads(run("ip", "-j", "-6", "neigh", "show", "to", GW6, "dev", wan))
    route, = json.loads(run("ip", "-j", "-6", "route", "get", HOST6))
    to_server, = json.loads(h.root("ip", "-j", "-6", "route", "get", SERVER6).stdout)
    to_host, = json.loads(h.root("ip", "-j", "-6", "route", "get", HOST6).stdout)
    assert nh["lladdr"] and route["gateway"] == GW6 and route["dev"] == wan
    assert to_server["dev"] == dev and to_host["dev"] == "eth0"
    return {"host": HOST6, "endpoint": SERVER6, "server_gateway": nh, "server_route": route,
            "router_to_server": to_server, "router_to_windows": to_host}


def guest(path, family, mode, host4, guest4, padding="", stress="", v6_capture="0", owned_dns="0", restart="0", split_dns="0"):
    if padding and padding != "none":
        assert padding in ("off", "tls", "flows")
        os.environ["WBD_OUTER_PADDING_MODE"] = padding
    import m0_h2228_three_runner_relay as h
    import m0_w3_wsl_l4_path as router
    out = Path(path)
    with ExitStack() as owned:
        if family == "6":
            topology = ipv6_path(owned, h, router)
        else:
            assert family == "4" and mode in ("normal", "fixed")
            owned.callback(router.teardown, devices=())
            topology = router.configure(host4)
        if split_dns=="1":
            from m0_h3119_split_system_dns import ROLES
            for role in ("system","manual","tunnel"):
                address,_=ROLES[role]
                if role!="tunnel":
                    h.root("ip","-4","addr","add",address+"/32","dev","eth0")
                    owned.callback(h.root,"ip","-4","addr","del",address+"/32","dev","eth0")
                script=str(Path(__file__).with_name("m0_h3119_split_system_dns.py"))
                prefix=["ip","netns","exec",h.NODE] if role=="tunnel" else []
                child=subprocess.Popen([*prefix,sys.executable,script,role,str(out)])
                def stop_dns(proc):
                    proc.terminate()
                    proc.wait(timeout=5)
                owned.callback(stop_dns,child)
                for _ in range(40):
                    if (out/f"h3119-{role}-authority.ready").is_file():break
                    if child.poll() is not None:raise RuntimeError("owned H3119 DNS listener exited "+role)
                    time.sleep(.1)
                else:raise RuntimeError("owned H3119 DNS listener did not start "+role)
        if owned_dns=="1":
            from m0_h3091_windows_dns_check import PHYSICAL
            h.root("ip","-4","addr","add",PHYSICAL+"/32","dev","eth0")
            owned.callback(h.root,"ip","-4","addr","del",PHYSICAL+"/32","dev","eth0")
            script=str(Path(__file__).with_name("m0_h3091_windows_dns_check.py"))
            def stop_dns(child):
                child.terminate();child.wait(timeout=5)
            for role,prefix in (("physical",[]),("tunnel",["ip","netns","exec",h.NODE])):
                child=subprocess.Popen([*prefix,sys.executable,script,role,str(out)])
                owned.callback(stop_dns,child)
                for _ in range(35):
                    if (out/f"h3091-{role}-authority.ready").is_file():break
                    if child.poll() is not None:raise RuntimeError("owned H3091 DNS listener exited")
                    time.sleep(.1)
                else:raise RuntimeError("owned H3091 DNS listener did not start")
        if v6_capture=="1":
            assert family=="6"
            from m0_h3071_windows_ipv6_capture import TARGET
            h.ns(h.NODE, "ip", "-6", "addr", "add", TARGET+"/64", "dev", router.WAN, "nodad")
            helper=subprocess.Popen(["ip","netns","exec",h.NODE,sys.executable,
                                     str(Path(__file__).with_name("m0_h3071_windows_ipv6_capture.py")),str(out)])
            def stop_probe():
                helper.terminate()
                helper.wait(timeout=5)
            owned.callback(stop_probe)
            for _ in range(40):
                if (out/"outer-ipv6-sink-ready").is_file():
                    break
                if helper.poll() is not None:
                    raise RuntimeError("private IPv6 probe listener failed")
                time.sleep(.1)
            else:
                raise RuntimeError("private IPv6 probe listener did not start")
        h.root("ethtool", "-K", router.VETH, "gro", "off", "gso", "off", "tso", "off")
        topology.update(namespace=h.NODE, server_interface=router.WAN)
        lanes = int(mode[4]) if mode.startswith("game") else 1
        if restart=="1":
            assert family=="4" and mode=="fixed"
            lanes=2 # The two sequential Normal/FEC6 generations have distinct physical source ports.

        if mode == "auto":
            owned.enter_context(authority(out, [], guest4, host4, topology["endpoint"]))
        wire_capture = owned.enter_context(ExitStack())
        wire_capture.enter_context(capture(out, [], router.VETH, topology["host"], topology["endpoint"], lanes))
        (out/"outer-topology.json").write_text(json.dumps(topology, indent=2)+"\n")
        print("OUTER_WSL_ROUTE_READY", json.dumps(topology), flush=True)
        if stress and stress != "none":
            while True:
                if (out/"outer-wire-stop").is_file():
                    wire_capture.close()
                    break
                if select([sys.stdin.buffer], [], [], .05)[0]:
                    return
        sys.stdin.buffer.read(1)
    print("OUTER_WSL_ROUTE_REMOVED", flush=True)


def verify_h3289_rx_pair_source(report, env):
    # A deliberately asymmetric, immutable package pair. Never relax
    # the original same-source rule on any other workflow/branch.
    assert env.get("GITHUB_ACTIONS")=="true" and env.get("GITHUB_EVENT_NAME")=="push" and env.get("RUNNER_ENVIRONMENT")=="github-hosted" and env.get("GITHUB_REF")=="refs/heads/experiment/h3289-game-rx-win-pair"
    assert env.get("WBD_OUTER_WIN_STARVATION")=="1" and env.get("WBD_WL_PUBLIC_MODE")=="game4-fec" and env.get("WBD_WL_NATIVE_OUTER_FAMILY")=="6" and env.get("WBD_PACKET_SCHEDULER")=="small-strict" and env.get("WBD_CLIENT_PRIORITY")=="high"
    assert env.get("WBD_M0_RX_PACKET_STATS")=="1" and env.get("WBD_H3289_GAME_RX_BATCH") in ("0","1")
    assert env.get("WIN_PRODUCT_SOURCE")==env.get("WBD_WL_BINARY_SOURCE")=="3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1"
    assert env.get("LINUX_BINARY_SRC")==env.get("H2882_LINUX_SOURCE")=="65176c94c210ff2d84b5d3f2abd466d057c00465"
    assert env.get("H2882_WIN_SOURCE")=="3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1"
    assert report["product_binary_source"]=="3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1" and report["linux_binary_source"]=="65176c94c210ff2d84b5d3f2abd466d057c00465"
    assert report["source"]==report["fixture_source"]==env["GITHUB_SHA"]


def verify(out, mode, family):
    source = os.environ["WIN_PRODUCT_SOURCE"]
    report = json.loads((out/(mode+"-report.json")).read_text())
    wire = json.loads((out/"outer-wire.json").read_text())
    client = (out/"client.log").read_text(errors="replace")
    server = (out/"server.log").read_text(errors="replace")
    assert report["source"] == report["fixture_source"] == os.environ["GITHUB_SHA"]
    if os.environ.get("WBD_H3112_TX_TURN")=="1":
        assert report["product_binary_source"] == report["linux_binary_source"] == source == os.environ["WBD_H3112_BUILD_SOURCE"]
    elif os.environ.get("WBD_H3113_STABILITY")=="1":
        assert report["product_binary_source"] == report["linux_binary_source"] == source == os.environ.get("WBD_H3113_BUILD_SOURCE",os.environ["GITHUB_SHA"])
    elif os.environ.get("WBD_H3115_RESTART")=="1":
        assert report["product_binary_source"] == source == os.environ["GITHUB_SHA"]
        assert report["linux_binary_source"] == "84111c2eaac58047eb2b5c2f2e9a86d089b8aefc"
        recovery = report["h3115_windows_restart"]
        assert recovery["stopped_process_tree"] and recovery["corrupt_primary_retired"] and recovery["post_relaunch_udp"]
        assert recovery["first_gui"] != recovery["second_gui"]
    elif os.environ.get("WBD_H3119_DNS"):
        assert report["product_binary_source"] == source == "00ab999e0cd198904ec4452f04864c7f42d1ae70"
        assert report["linux_binary_source"] == "84111c2eaac58047eb2b5c2f2e9a86d089b8aefc"
        assert "H2962_REAL_GUI_APPLIED_PASS" in client
        assert "H3119_WIN_GUI_DNS_CONFIG_SAVED_AND_SENT" in client
        assert all((out/f"h3119-{phase}.json").is_file() for phase in ("before","active","after"))
    elif os.environ.get("WBD_H3091_DNS")=="1" or os.environ.get("WBD_H3111_UPLINK")=="1":
        assert report["product_binary_source"]==source
        assert report["linux_binary_source"]=="0dcc8b0b4e0957bff367bed831cd64d398d15d7a"
    elif os.environ.get("GITHUB_REF")=="refs/heads/experiment/h3289-game-rx-win-pair":
        verify_h3289_rx_pair_source(report,os.environ)
    else:
        assert report["product_binary_source"] == report["linux_binary_source"] == source
    assert report["mode_public"] == "PASS_ACTUAL_WINDOWS_LINUX_NATIVE_"+mode
    assert report["windows_ready"] == "PASS_TRUE_TLS_RUST_WINTUN_WINXDP_OS_WAL"
    h3113_gui=os.environ.get("WBD_H3113_GUI_EXIT_CASE")=="1"
    split_dns=os.environ.get("WBD_H3119_DNS") in ("system","manual")
    assert report["stop"] == ("PASS_GUI_OWNED_RECOVERY_LINUX_JOINED" if h3113_gui else "PASS_BOTH_OWNED")
    if h3113_gui:
        assert "H3113_REAL_GUI_CHILD_EXIT_RESTORED" in client
        assert "WBD_WINDOWS_NATIVE_DISCONNECTED_V1 wal_restored=1 rust_stopped=1" not in client
    assert report["app_duplex"] == "PASS_ACTUAL_TWO_OS_KERNEL_UDP"
    if split_dns:
        actual=report["actual_kernel_udp"]
        assert actual["linux"]["local"] == "203.0.113.77" and actual["windows"]["remote"] == "203.0.113.77"
        dns=report["h3119_dns"]
        assert len(dns["physical_queries"])==len(dns["nonmatching_tunnel_queries"])==2
    else:
        assert "outer_app" in report and report["tcp_duplex"] == "PASS_REAL_WINDOWS_TO_LINUX_NATIVE_ORIGIN_TCP"
    assert wire["version"] == family
    mtu = inner_mtu(mode, family)
    assert report["plan027a_windows_os_inner_mtu_verified"] == report["plan027a_linux_actual_inner_os_mtu"] == mtu
    for role, text in (("Windows", client), ("Linux", server)):
        start = re.findall(r"WBD_DUAL_RUST_TCP_OWNER_START generation=(\d+)", text)
        stopped = re.findall(r"WBD_DUAL_RUST_TCP_OWNER_STOP generation=(\d+)", text)
        if role == "Windows" and h3113_gui:
            assert len(start) == 1 and not stopped
        elif role == "Linux" and os.environ.get("WBD_H3115_RESTART")=="1":
            assert sorted(start)==sorted(stopped) and 1<=len(start)<=2, (role,start,stopped)
        elif role == "Linux" and os.environ.get("WBD_OUTER_MIXED_QOS") == "1":
            mixed = report["outer_mixed_qos"]
            assert mixed["status"] == "PASS" and mixed["concurrent_native_owners"] == 2
            assert mixed["linux_stop"]["exit"] == 0 and sorted(start) == sorted(stopped) and len(start) == 2
        else:
            assert start == stopped and len(start) == 1, (role, start, stopped)
    markers = ("WBD_XDP_RX_READY", "WBD_XDP_TX_READY")
    if not h3113_gui:
        markers += ("WBD_XDP_RX_STOP", "WBD_XDP_TX_STOP", "wal_restored=1 rust_stopped=1")
    for marker in markers:
        assert marker in client, marker
    for suffix in (".n4-owned-wal", ".n4-owned-wal.routes"):
        assert not (out/("owned-wal.json"+suffix)).exists()
    if family == 6:
        route = re.search(r"WBD_WINDOWS_COLD_PHYSICAL_IPV6_NLMTU_READBACK [^\r\n]*source6=(\S+) physical_mtu=(\d+) next_hop6=(\S+)", client)
        assert route and ip_address(route[1]) == ip_address(HOST6) and int(route[2]) >= 1460 and ip_address(route[3]) == ip_address(GUEST6)
        if mode == "auto":
            assert "selected6="+SERVER6 in client and "source=physical_WinXDP_dns_AAAA" in client
    if "WBD_M0_ARCH_L4 active=1" in server:
        rings = re.findall(r"WBD_M0_ARCH_L4_STOP published=(\d+) completed=(\d+) full=\d+ kicks=\d+ pending=(\d+)", server)
        assert rings and all(int(p) and p == c and pending == "0" for p, c, pending in rings), rings
    priority, scheduler = os.environ.get("WBD_CLIENT_PRIORITY"), os.environ.get("WBD_PACKET_SCHEDULER")
    if priority or scheduler:
        rank = {"normal": 0, "low": 1, "high": 2}[priority or "normal"]
        small = (scheduler or "flow-fair") == "small-strict"
        role = "game" if mode.startswith("game") else "normal"
        win_qos = f"WBD_WINDOWS_NATIVE_PACKET_SCHEDULER carrier={role} scheduler={scheduler or 'flow-fair'} stage=ready_before_seal"
        # Two independent product receipts, in addition to the actual
        # GUI's own Save / original Go --check-config / active checks.
        linux_role = role + mode[4] if role == "game" else role
        linux_qos = f"WBD_CLIENT_QOS_APPLIED server=true priority={rank} small={str(small).lower()} carrier={linux_role} backend=l4"
        assert win_qos in client and linux_qos in server, (win_qos, linux_qos)
        strict_probe = os.environ.get("WBD_OUTER_STRESS_QOS_UDP_BYTES")
        actual_ready = re.findall(
            rf"WBD_WINDOWS_NATIVE_PACKET_SCHEDULER_STOP carrier={role} scheduler={scheduler or 'flow-fair'} reordered_turns=(\d+) reordered_sources=(\d+) stage=ready_before_seal", client)
        if strict_probe:
            assert strict_probe=="128" and small and len(actual_ready)==1, actual_ready
            turns, moved=map(int,actual_ready[0])
            assert turns>0 and moved>=2*turns, actual_ready
            stress=json.loads((out/"outer-stress.json").read_text())
            assert stress["udp_datagram_bytes"]==128 and stress["tcp"]["exact_hash_and_eof"]
        if os.environ.get("WBD_M0_OUTER_GUI_LIVE") == "1":
            assert report["outer_gui_live"]["result"] == "PASS" and report["outer_gui_live"]["owned_stop"]
        (out/"outer-qos.json").write_text(json.dumps({"source": source,"harness": os.environ["GITHUB_SHA"],
              "mode": mode,"family": family,"client_ready": win_qos, "server_admitted": linux_qos,
              "gui": report.get("outer_gui_live"), "actual_ready": actual_ready,"stop": report["stop"]},indent=2)+"\n")
    pad = os.environ.get("WBD_OUTER_PADDING_MODE") or None
    if pad is not None:
        row = {"harness_sha": os.environ["GITHUB_SHA"], "source_sha": source,
               "mode": mode, "family": family, "padding": pad, "wire": wire,
               "client": read_pad(out/"client.log", "client", pad, mode, windows=True),
               "server": read_pad(out/"server.log", "server", pad, mode),
               "stop": report["stop"]}
        (out/"outer-padding.json").write_text(json.dumps(row, indent=2)+"\n")
        print("OUTER_PADDING_PASS", json.dumps(row), flush=True)
    if os.environ.get("WBD_H3111_UPLINK")=="1":
        idx=int(os.environ["WBD_H3111_TEST_IFINDEX"])
        assert f"WBD_WINDOWS_SELECTED_UPLINK ifindex={idx} address_bits={32 if family == 4 else 128}" in client
        assert re.search(rf"WBD_WINDOWS_COLD_PHYSICAL_IPV{family}_NLMTU_READBACK generation=1 ifindex={idx} ",client)
        app=report.get("outer_app")
        q={"source":source,"harness":os.environ["GITHUB_SHA"],"server_source":report["linux_binary_source"],
            "switch_scope":"WSL_OWNED_TEST_ADAPTER_ONLY","selected_ifindex":idx,"mode":mode,
            "outer_family":family,"wire_lanes":len(wire["lanes"]),"udp":report["app_duplex"],
            "udp_datagrams_each_way":app["client"]["udp"]["datagrams"] if app else min(r["received"] for r in actual.values()),
            "windows_to_linux_tcp_bytes":app["client"]["tcp"]["tx"]["bytes"] if app else None,
            "linux_to_windows_tcp_bytes":app["server"]["tcp"]["tx"]["bytes"] if app else None,
            "tcp":report["tcp_duplex"],"stop":report["stop"],"physical_ax200":"NOT_RUN","windows_home":"NOT_RUN"}
        (out/"h3111-selected-uplink.json").write_text(json.dumps(q,indent=2)+"\n")
        print("H3111_SELECTED_UPLINK_NATIVE_BUSINESS_PASS",json.dumps(q),flush=True)
    print("NATIVE_OUTER_WINDOWS_PASS", json.dumps({"source": source, "harness": os.environ["GITHUB_SHA"], "family": family, "mode": mode,
          "wire": wire, "os_mtu": mtu, "app": report.get("outer_app"), "stop": report["stop"]}), flush=True)


def host():
    assert os.environ.get("GITHUB_ACTIONS") == "true" and os.name == "nt"
    mode, family = os.environ["WBD_WL_PUBLIC_MODE"], os.environ["WBD_WL_NATIVE_OUTER_FAMILY"]
    out = Path("result/wl-public").resolve()

    def unix(path):
        p = Path(path).resolve()
        return "/mnt/"+p.drive[0].lower()+"/"+p.relative_to(p.anchor).as_posix()

    v6_capture=(family=="6" and os.environ.get("WBD_H3071_IPV6_CAPTURE")=="1")
    owned_dns=os.environ.get("WBD_H3091_DNS")=="1"
    split_dns=os.environ.get("WBD_H3119_DNS") in ("system","manual")
    if split_dns:
        from m0_h3119_split_system_dns import observe
    if owned_dns:
        assert os.environ.get("GITHUB_EVENT_NAME")=="push" and os.environ.get("GITHUB_REF")=="refs/heads/experiment/m0-win-android-integration-h3085"
        assert os.environ.get("WIN_PRODUCT_SOURCE")=="677e795510e91f4d76f7972696860127c55d0932"
    router_log = out/"outer-router.log"
    with router_log.open("w") as log:
        owner = subprocess.Popen(["wsl.exe", "-d", "Ubuntu", "-u", "root", "--", "python3", "-u",
                                  unix(__file__), "guest", unix(out), family, mode,
                                  os.environ["WBD_OUTER_HOST4"], os.environ["WBD_OUTER_GUEST4"],
                                  os.environ.get("WBD_OUTER_PADDING_MODE") or "none",
                                  os.environ.get("WBD_OUTER_STRESS") or "none","1" if v6_capture else "0","1" if owned_dns else "0",
                                  "1" if os.environ.get("WBD_H3115_RESTART")=="1" else "0","1" if split_dns else "0"],
                                  stdin=subprocess.PIPE, stdout=log, stderr=subprocess.STDOUT)
        try:
            for _ in range(240):
                if owner.poll() is not None:
                    raise RuntimeError("WSL setup: "+router_log.read_text(errors="replace")[-1200:])
                if "OUTER_WSL_ROUTE_READY" in router_log.read_text(errors="replace"):
                    break
                time.sleep(.1)
            else:
                raise TimeoutError("WSL route or capture readiness")
            if split_dns:
                observe(out,"before")
            if owned_dns:
                from m0_h3091_windows_dns_check import run as dns_probe
                dns_probe(out,"before")
            if v6_capture:
                from m0_h3071_windows_ipv6_capture import run
                run(out,"before")
            subprocess.run([sys.executable, "-u", "tools/m0_wl_public_modes_e2e.py"], timeout=900 if os.environ.get("WBD_H3062_BIDIRECTIONAL") else 620 if os.environ.get("WBD_H3058_BROWSER_UPLOAD") else 300 if os.environ.get("WBD_OUTER_STRESS") else 240, check=True)
            if v6_capture:
                run(out,"after")
            if owned_dns:
                dns_probe(out,"after")
            if split_dns:
                observe(out,"after")
        finally:
            owner.stdin.close()
            try:
                owner.wait(timeout=20)
            except subprocess.TimeoutExpired:
                owner.terminate()
                raise
    if owner.returncode != 0 or "OUTER_WSL_ROUTE_REMOVED" not in router_log.read_text():
        raise RuntimeError("WSL wire or cleanup failed: "+router_log.read_text(errors="replace")[-1200:])
    verify(out, mode, int(family))
    if os.environ.get("WBD_OUTER_WIN_STARVATION") == "1":
        sample = json.loads((out/"outer-starvation.json").read_text())
        assert sample["status"] == "MEASURED", sample["status"]
    elif os.environ.get("WBD_OUTER_STRESS"):
        sample = json.loads((out/"outer-stress.json").read_text())
        assert sample["status"] in ("MEASURED", "MEASURED_GENERATOR_LIMITED"), sample["status"]


if __name__ == "__main__":
    if sys.argv[1:] and sys.argv[1] == "guest":
        guest(*sys.argv[2:])
    else:
        host()
