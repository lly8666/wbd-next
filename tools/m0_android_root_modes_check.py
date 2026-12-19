"""Publish only fixed H3044 stock Android runtime observations, not source logs."""
import argparse
import json
from pathlib import Path
import re

from m0_android_root_postauth_check import SHA1, SHA256, Rejected, check, read_bounded

GROUPS = {
    "normal4": ("normal4",),
    "normal-dns": ("normal4","normal-fixed4"),
    "normal-fec": ("normal-fixed4", "normal-auto4"),
    "normal-auto": ("normal-auto4",),
    "normal-fixed-reprobe": ("normal-fixed4",),
    "game2": ("game2-off4", "game2-fixed4"),
    "game4": ("game4-off4", "game4-fixed4"),
}
PROFILES = {
    "normal4": ("normal", "off", 1),
    "normal6-default": ("normal", "off", 1),
    "normal-fixed6": ("fec-fixed", "fixed6", 1),
    "normal-fixed4": ("fec-fixed", "fixed1", 1),
    "normal-auto4": ("fec-auto", "auto", 1),
    "game2-off4": ("game2", "off", 2),
    "game2-fixed4": ("game2", "fixed1", 2),
    "game4-off4": ("game4", "off", 4),
    "game4-fixed4": ("game4", "fixed1", 4),
}


def progress(directory, profile):
    try:
        raw = read_bounded(directory / profile / "android-root-client.log", 2 * 1024 * 1024,
                           "NATIVE_LOG_UNAVAILABLE").decode("utf-8", errors="replace")
    except Rejected:
        raw = ""
    mode, _, lanes = ("normal", "off", 1) if profile=="normal6-default" else PROFILES[profile]
    ready = ("V4_ORIGINAL_GO_CLIENT_NATIVE_READY role=client Rust_owner=active real_raw_tun=1"
             if lanes == 1 else f"V4_ORIGINAL_GO_GAME_NATIVE_READY role=client lanes={lanes} original_tls=1 rust_m4=1")
    retired = sum(bool(re.fullmatch(r"(?:[0-9]{4}/[0-9]{2}/[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2} )?"
                                   r"V4_PUBLIC_ANDROID_IPV4_COLD_RX_RETIRED role=client", line))
                  for line in raw.splitlines())
    marker=directory/profile/"h3045-native-phase.txt"
    result={}
    if marker.is_file():
        phase=read_bounded(marker,100,"PHASE_RECEIPT_UNAVAILABLE").decode("ascii")
        stages=("INPUT","BEFORE_PHYSICAL_WIFI_CONTROL","BEFORE_MANAGED_DNS_SCOPE","PREPARE_PRIVATE_SESSION","WAIT_ORIGINAL_SERVER","SPAWN_ORIGINAL_CLIENT",
                "WAIT_ANDROID_NATIVE_READY","OWNED_ROUTE_AND_MTU","ORDINARY_APPLICATION_EXCHANGE","OWNED_STOP")
        result={"native_fixture_phase":phase if phase in stages else "UNVERIFIED",
                "client_log_nonempty":bool(raw),"go_entry_observed":"V4_PUBLIC_ANDROID_GO_ENTRY role=client" in raw,
                "arguments_accepted":"V4_PUBLIC_ANDROID_GO_ARGS_ACCEPTED role=client" in raw,
                "underlay_selected":"V4_PUBLIC_UNDERLAY_SELECTED" in raw,
                "tls_verified":"V4_PUBLIC_ANDROID_TLS_HANDSHAKE_VERIFIED role=client" in raw}
    return {"cold_rx_retirements": min(retired, 99), "native_ready": ready in raw,
            "uid_route_installed": "V4_PUBLIC_ANDROID_UID_ROUTE_INSTALLED " in raw, **result}


def check_exchange(exchange, lease, phase):
    app, peer = exchange["android"], exchange["origin"]
    check(app["result"] == "PASS" and app["socket_path"] == "default-unbound" and
          app["traffic_phase"] == phase and
          app["app_foreground_requested"] == app["app_window_focused"] ==
          app["app_window_focused_after"] == "true" and
          app["udp_source"] == app["tcp_source"] == lease and
          int(app["uid"]) == exchange["ordinary_android_uid"] >= 10000, "ORDINARY_UID_PATH_UNVERIFIED")
    check(peer["tcp_bytes"] == [65573, 131101] and
          app["tcp_eof"] == peer["tcp_eof"] == "true" and
          app["udp_datagrams"] == peer["udp_datagrams"] == "4" and
          all(app[k] == peer[k] and SHA256.fullmatch(app[k])
              for k in ("tcp_up", "tcp_down", "udp_up", "udp_down")), "BUSINESS_BYTES_UNVERIFIED")
    return {"tcp_bytes": [65573, 131101], "udp_datagrams": 4,
            "udp_bytes_each": peer["udp_bytes_each"], "matching_sha256": True, "tcp_eof": True}


def check_mode(item, profile, witness, *, fixed_profile=None):
    mode, fec, lanes = ("normal", "off", 1) if profile=="normal6-default" else PROFILES[profile]
    if fixed_profile is not None:
        check(profile=="normal-fixed4" and fixed_profile in (1,6), "FIXED_PROFILE_UNVERIFIED")
        fec=f"fixed{fixed_profile}"
    check((item["profile"], item["family"], item["mode"], item["configured_fec"], item["lanes"]) ==
          (profile, 6 if profile in ("normal6-default","normal-fixed6") else 4, mode, fec, lanes), "MODE_MISMATCH")
    check(item["carriers"]["android"] == "raw" and
          item["carriers"]["linux"] == "l4" and
          item["origin_fixture_nat"] is False, "NATIVE_CARRIER_UNVERIFIED")
    check(item["linux_server_mode"] == "shared" and item["android_outer_repair"] == "off",
          "GUI_DEFAULT_OUTER_POLICY_UNVERIFIED")
    check(item["outer_mtu"] == 1350 and 576 <= item["inner_mtu"] <= 1310 and
          item["inner_mtu"] == min(item["live_tun_mtu"].values()), "MTU_UNVERIFIED")
    check(witness["native_ready"] and witness["uid_route_installed"] and (profile in ("normal6-default","normal-fixed6") or witness["cold_rx_retirements"] == lanes),
          "ANDROID_IPV4_COLD_RX_UNVERIFIED")
    if lanes > 1:
        strength = "mode=fixed profile=1" if fec == "fixed1" else "mode=off profile=0"
        for side, role in (("android","client"),("linux","server")):
            check(item["observed_fec"][side] == f"V4_PUBLIC_GAME_FEC_APPLIED role={role} lanes={lanes} {strength}",
                  "GAME_FEC_UNVERIFIED")
        if fec != "off":
            counts={}
            for side in ("android","linux"):
                value=item["observed_fec"][side+"_data"]
                check(value["source_offered"]>0 and value["parity_copied"]>0,"GAME_FEC_DATA_UNVERIFIED")
                counts[side]={k:value[k] for k in ("source_offered","parity_copied","recovered_candidate")}
            witness["native_fec"]=counts
    elif fec != "off":
        target = "fixed" if fec.startswith("fixed") else "auto"
        for side in ("android","linux"):
            state = item["observed_fec"][side]
            check(state["mode"] == target and 0 <= state["profile"] <= 6 and
                  0 <= state["applied"] <= state["requested"] and state["requested"] > 0 and
                  state["pending"] is (state["requested"] != state["applied"]),
                  "NORMAL_FEC_UNVERIFIED")
            if target == "fixed":
                check(state["profile"] == int(fec[-1]) and state["applied"] > 0 and not state["pending"],
                      "FIXED_PROFILE_UNVERIFIED")
        witness["native_fec"]={side:{k:item["observed_fec"][side][k]
                                  for k in ("profile","requested","applied","pending")} for side in ("android","linux")}
        rx=item["observed_fec"]["android_rx"]
        check(rx["source_accepted"]>0 and rx["parity_accepted"]>0,"NORMAL_FEC_DATA_UNVERIFIED")
        witness["native_fec"]["android_rx"]={k:rx[k] for k in
            ("source_accepted","parity_accepted","systematic_tun","recovered_tun")}
    business = check_exchange(item["tcp_udp"], item["android_lease"], "business")
    check(business["udp_bytes_each"] == 47 + 512 + 987 + item["inner_mtu"] - 28, "NEAR_MTU_UDP_UNVERIFIED")
    stop = item["stop"]
    check(stop["owned_tuns_removed"] is True and stop["android"]["joined_reader"] is True and
          stop["linux"]["joined_reader"] is True and
          "V4_PUBLIC_ANDROID_UID_ROUTE_REMOVED" in item["production_route_stop"], "OWNED_STOP_UNVERIFIED")
    witness.update(status="PASS", fec=fec, lane_count=lanes, business=business,
                   outer_mtu=1350, inner_mtu=item["inner_mtu"], android_outer_repair="off",
                   linux_server_mode="shared", owned_stop=True)


def check_dns(item):
    observed=item["connected_system_dns"]
    safe={}
    for phase in ("before","connected","after"):
        row=observed[phase]
        path=row.get("query_path")
        if path not in ("PHYSICAL_WIFI","AUTHENTICATED_TUN_LEASE"):
            path="UNVERIFIED"
        exchange=(row.get("status")=="PASS" and row.get("system_resolver_unbound") is True and
                  row.get("answer_matches") is True and row.get("authoritative_nxdomain") is True)
        safe[phase]={"status":"PASS" if exchange and path=="PHYSICAL_WIFI" else "FAIL",
                     "observed_exchange":exchange,"query_path":path}
    return safe


def check_bootstrap(item):
    proof=item["bootstrap_dns"]
    return (proof["scope"]=="owned WLAN/TAP; original Go explicit bootstrap only" and
            proof["resolver_ipv4"]==proof["answer_ipv4"]=="10.248.79.2" and
            proof["guest_query_ipv4"]=="10.248.79.3" and
            proof["a_requests_observed"]>0 and proof["a_responses_observed"]>0 and
            proof["android_network_handle"]>0)


def capture_clean_mode_ui(menu,gui):
    clean=menu.get("clean_ui") or {}
    transport={mode:{"fixed_profile":fec,"game4_copy_schedule":copy}
               for mode,fec,copy in (("normal",False,False),("fec-fixed",True,False),
                                     ("game4",False,True),("game4-fixed",True,True))}
    routing={"all_apps_default":True,"full_hides_cidrs":True,"split_exposes_cidrs":True}
    system_dns={"one_read_only_policy":True,"legacy_controls_visible":False}
    boot={"ipv6_literal_hidden":True,"ipv4_literal_hidden":True,"hostname_editable":True}
    phases=("TRANSPORT_VISIBILITY","ROUTING_VISIBILITY","SYSTEM_DNS_VISIBILITY","BOOTSTRAP_VISIBILITY","COMPLETE")
    phase=clean.get("phase")
    clean_pass=(clean.get("status")=="PASS" and phase=="COMPLETE" and clean.get("transport")==transport
                and clean.get("routing")==routing and clean.get("system_dns")==system_dns
                and clean.get("bootstrap")==boot)
    gui["mode_controls"]={"status":"PASS" if clean_pass else "FAIL",
                          "phase":phase if phase in phases else "UNVERIFIED"}
    observed=clean.get("transport_steps") or {}
    stage=observed.get("stage")
    mode=observed.get("mode")
    typed_stages=("ADVANCED_DISCOVERY","ADVANCED_BUTTON","ADVANCED_OPEN_READBACK","MODE_SPINNER",
        "MODE_MENU_ITEM","MODE_SELECTED_READBACK","CONNECTION_PAGE_READBACK","SETTINGS_PAGE_READBACK",
        "FEC_VISIBILITY","GAME4_COPY_VISIBILITY","COMPLETE")
    if isinstance(observed,dict) and observed:
        reported=observed.get("transport") or {}
        gui["mode_controls"]["transport_steps"]={
            "stage":stage if stage in typed_stages else "UNVERIFIED",
            "mode":mode if mode in transport or mode=="NONE" else "UNVERIFIED",
            "completed":{k:v for k,v in transport.items() if reported.get(k)==v},
        }
    if clean_pass:
        gui["mode_controls"].update(transport=transport,routing=routing,system_dns=system_dns,bootstrap=boot)


def main():
    cli=argparse.ArgumentParser()
    cli.add_argument("--business-dir",type=Path,required=True)
    cli.add_argument("--group",choices=tuple(GROUPS),required=True)
    cli.add_argument("--source",required=True)
    cli.add_argument("--harness-source",help="explicit source for a pinned-product replay; defaults to --source")
    cli.add_argument("--receipt",type=Path,required=True)
    cli.add_argument("--require-system-dns",action="store_true")
    cli.add_argument("--require-clean-ui",action="store_true")
    opts=cli.parse_args()
    source=opts.source if SHA1.fullmatch(opts.source) else "UNVERIFIED"
    cases={p:{"status":"NOT_RUN"} for p in GROUPS[opts.group]}
    receipt={"schema":"H3044_ANDROID_MODE_V1","source":source,"group":opts.group,"cases":cases,
             "scope":"STOCK_API35_X64_WIFI_ROOT_CLI","physical_phone":"NOT_RUN",
             "third_party_app_root_manager":"NOT_RUN","status":"FAIL"}
    try:
        check(source!="UNVERIFIED","SOURCE_ID_INVALID")
        data=json.loads(read_bounded(opts.business_dir/"result.json",512*1024,"FIXTURE_RECEIPT_UNAVAILABLE"))
        harness=opts.harness_source or source
        check(SHA1.fullmatch(harness) and data["source_sha"]==source and
              data["harness_sha"]==harness,"EXACT_SOURCE_UNVERIFIED")
        if opts.harness_source:
            receipt["harness_sha"]=harness
        stages=("OWNED_WIRE","BOOTSTRAP_AUTHORITY","SYSTEM_DNS_AUTHORITY","DHCP","STOCK_AVD","GUI",
                "STOCK_ADB_ROOT","OWNED_LINK","NATIVE_PROVENANCE","ANDROID_NETWORK_READBACK",
                "NATIVE_BUSINESS","OWNED_CLEANUP","COMPLETE")
        receipt["fixture_stage"]=data["fixture_stage"] if data.get("fixture_stage") in stages else "UNVERIFIED"
        check(data["business_group"]==opts.group and data["expected_business_profiles"]==list(cases),
              "FIXTURE_PROFILE_SET_MISMATCH")
        if opts.require_clean_ui:
            capture_clean_mode_ui(data.get("app_menu") or {},receipt.setdefault("gui",{}))
        for p, witness in cases.items():
            witness.update(progress(opts.business_dir,p))
            item=data.get("direct_cli_business",{}).get(p)
            if item is None:
                if (opts.business_dir/p).is_dir():
                    witness.update(status="FAIL",reason="NATIVE_TRIAL_NOT_PASSED")
                continue
            try:
                check_mode(item,p,witness)
                if opts.require_system_dns:
                    if opts.group=="normal-dns" and p=="normal-fixed4":
                        witness["peer_bootstrap_dns"]="PASS" if check_bootstrap(item) else "FAIL"
                    witness["android_system_dns"]=check_dns(item)
                    witness["selected_network_dns_readback"]=item.get("selected_network_dns_verified") is True
                    negative=item.get("same_resolver_non_dns_tcp") or {}
                    path=negative.get("source_path")
                    if path not in ("PHYSICAL_WIFI","AUTHENTICATED_TUN_LEASE"):
                        path="UNVERIFIED"
                    origin=negative.get("origin_source")
                    expected_origin="SERVER_LOCAL_ALIAS"
                    step=negative.get("stage")
                    steps=("ORIGIN_BIND","APP_START","APP_FOREGROUND","APP_EXCHANGE","ORIGIN_EXCHANGE","CROSSCHECK","COMPLETE")
                    intact=(negative.get("status")=="PASS" and path=="AUTHENTICATED_TUN_LEASE" and
                            step=="COMPLETE" and origin==expected_origin and
                            negative.get("tcp_bytes")==[773,1021] and negative.get("hash_and_eof") is True)
                    witness["same_resolver_non_dns_tcp"]={"status":"PASS" if intact else "FAIL","query_path":path,
                                                         "origin_source":origin if origin==expected_origin else "UNVERIFIED",
                                                         "stage":step if step in steps else "UNVERIFIED"}
                    if intact:
                        witness["same_resolver_non_dns_tcp"].update(tcp_bytes=[773,1021],hash_and_eof=True)
                    lifecycle=item.get("owned_dns_rule_lifecycle") or {}
                    witness["dns_owner"]={key:lifecycle.get(key) is True for key in
                        ("active_owned_dns_rule","kernel_apply_readback","kernel_stop_readback","owned_dns_rule_removed")}
            except Rejected as err:
                witness.update(status="FAIL",reason=str(err))
            except (KeyError,TypeError,ValueError):
                witness.update(status="FAIL",reason="MODE_RECEIPT_INVALID")
        check(data["status"]=="PASS_SCOPED" and data["business_qualification"]=="PASS_SCOPED_STOCK_ROOTED_CLI"
              and all(c["status"]=="PASS" for c in cases.values()),"BUSINESS_NOT_PASSED")
        check(data["stock_selinux"]=="Enforcing" and data["adbd_uid_after"]==2000 and
              data["stock_system"]["ro.build.version.sdk"]=="35" and
              data["stock_system"]["ro.product.cpu.abi"]=="x86_64" and
              data["ordinary_app_network"]["network_transport"]=="WIFI" and
              data["emulator_wifi_profile"]=="VirtioWifi,-WiFiPacketStream", "STOCK_SCOPE_UNVERIFIED")
        if opts.group in ("normal4","normal-dns"):
            menu=data.get("app_menu",{})
            prefs=menu.get("profile_readback",{})
            gui=receipt.setdefault("gui",{})
            gui.update(save_reopen=False,app_root_connect="NOT_RUN")
            gui["save_reopen"]=(menu.get("adb_uid")==2000 and prefs.get("saved") is True and
                               prefs.get("reopened") is True and menu.get("app_root_launch")=="NOT_RUN")
            controls=data["direct_cli_business"]["normal4"]["direct_wlan_controls"]
            # Before/after prove the same ordinary UID had real direct WLAN traffic.
            for phase in ("before","after"):
                check_exchange(controls[phase],"10.248.79.3","wifi-control")
            receipt["direct_wifi_bookends"]=True
            if opts.require_system_dns:
                expected={"outer_mtu":1350,"network_policy":"PEER_COMPATIBLE_ANDROID_DEFAULT",
                        "dns_policy":"ANDROID_SYSTEM_PRIVATE_DNS_UNCHANGED"}
                valid_prefs=(prefs.get("cold_defaults")==dict(expected,mode="normal",fixed_profile=None) and
                             prefs.get("reopened_settings")==dict(expected,mode="fec-fixed",fixed_profile=1))
                gui["defaults_readback"]=valid_prefs
                gui["actual_cellular_fallback"]="NOT_RUN"
                if valid_prefs:
                    gui.update(cold_defaults=prefs["cold_defaults"],reopened_settings=prefs["reopened_settings"])
                check(all(all(row["status"]=="PASS" for row in w["android_system_dns"].values())
                          for w in cases.values()),"CONNECTED_ANDROID_LAN_DNS_PATH_UNVERIFIED")
                check(all(w["selected_network_dns_readback"] for w in cases.values()),
                      "DHCP_DNS_STOCK_NETWORK_READBACK_UNVERIFIED")
                check(all(w["same_resolver_non_dns_tcp"]["status"]=="PASS" for w in cases.values()),
                      "NON_DNS_TCP_OWNED_TUN_UNVERIFIED")
                check(all(all(w["dns_owner"].values()) for w in cases.values()),"DNS_RULE_INSTALL_STOP_UNVERIFIED")
                if opts.group=="normal-dns":
                    check(cases["normal-fixed4"]["peer_bootstrap_dns"]=="PASS","PROTECTED_PEER_BOOTSTRAP_DNS_UNVERIFIED")
                check(valid_prefs,"REAL_APK_DEFAULTS_OR_PERSISTENCE_UNVERIFIED")
            check(gui["save_reopen"],"REAL_APK_SAVE_REOPEN_UNVERIFIED")
            if opts.require_clean_ui:
                check(gui["mode_controls"]["status"]=="PASS","MODE_CONTEXT_UI_UNVERIFIED")
        receipt["status"]="PASS"
    except Rejected as err:
        receipt["reason"]=str(err)
    except (KeyError,TypeError,ValueError):
        receipt["reason"]="FIXTURE_RECEIPT_INVALID"
    opts.receipt.write_text(json.dumps(receipt,indent=2)+"\n",encoding="utf-8")
    print("H3044_MODES",opts.group,receipt["status"],receipt.get("reason",""))
    return 0 if receipt["status"]=="PASS" else 1


if __name__=="__main__":
    raise SystemExit(main())
