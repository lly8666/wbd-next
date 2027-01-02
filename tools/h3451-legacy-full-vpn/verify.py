import json,pathlib,sys,re
p=pathlib.Path(sys.argv[1])
nonce=(p/"nonce.txt").read_text().strip()
j=json.loads((p/"fd-report.json").read_text());j["source_sha"]=sys.argv[2];j["scope"]="all-app IPv4 VPN with two ordinary apps and exact owned UDP target"
events=[json.loads(s) for s in (p/"runner-endpoint.jsonl").read_text().splitlines() if s.startswith("{")]
owned={e["payload"] for e in events if e["event"]=="rx_and_reply"}
j["runner_receipts"]=events
log=(p/"vpn-log.txt").read_text()
cl=(p/"client-log.txt").read_text()
owner=re.search(r"VPN_ESTABLISHED uid=(\d+).*route=0.0.0.0/0 apps=ALL_IPV4",log)
net=re.search(r"APP_VPN_NETWORK (\d+) iface=([A-Za-z0-9_.-]+)",log)
client=re.search(r"CLIENT_VPN_NETWORK (\d+) iface=([A-Za-z0-9_.-]+) uid=(\d+)",cl)
j["owner_uid"]=int(owner.group(1)) if owner else None
j["second_uid"]=int(client.group(3)) if client else None
j["vpn_network"]=net.group(1) if net else None
j["vpn_iface"]=net.group(2) if net else None
j["appA_echo_ids"]=sorted(set(re.findall(r"APP_ECHO fullvpn/"+nonce+r"/A/(\d+)",log)),key=int)
j["appB_echo_ids"]=sorted(set(re.findall(r"CLIENT_ECHO fullvpn/"+nonce+r"/B/(\d+)",cl)),key=int)
j["appA_tun_ids"]=sorted(set(re.findall(r"TUN_RX fullvpn/"+nonce+r"/A/(\d+)",log)),key=int)
j["appB_tun_ids"]=sorted(set(re.findall(r"TUN_RX fullvpn/"+nonce+r"/B/(\d+)",log)),key=int)
j["outer_token_seen_in_vpn"]="OUTER_CAPTURED" in log
j["inner_token_seen_at_runner"]=any(e["event"]=="unexpected_vpn_payload" for e in events)
before=(p/"connectivity-before.txt").read_text()
after=(p/"connectivity-after-vpn-stop.txt").read_text()
links=(p/"links-after.txt").read_text()
j["vpn_tun_removed"]=bool(net and not re.search(r"(?m)^\d+: "+re.escape(net.group(2))+r":",links))
j["vpn_network_removed"]=bool(net and not re.search(r"NetworkAgentInfo\{network\{"+re.escape(net.group(1))+r"\}",after))
j["wifi_still_present"]="InterfaceName: wlan0" in after and bool(re.search(r"(?m)^\d+: wlan0:",links))
j["vpn_closed"]="VPN_CLOSED" in log and "STOP_ACTIVITY_CALL true" in log
j["second_client_stopped"]="CLIENT_STOPPED" in cl
j["actual_ipv4_default_route"]=bool(net and (any("network{"+net.group(1)+"}" in line and "0.0.0.0/0" in line and "TRANSPORT" not in line[:20] for line in before.splitlines()) or re.search(r"(?m)^\s*(?:default|0\.0\.0\.0/0)\s+(?:[^\n]*?\s+)?dev\s+"+re.escape(net.group(2))+r"(?:\s|$)",(p/"routes-before.txt").read_text())))
# In addition to actual network state, require distinct owner and second app UIDs on same VPN.
j["distinct_uid_same_vpn"]=bool(owner and net and client and owner.group(1)!=client.group(3) and net.group(1)==client.group(1) and net.group(2)==client.group(2))
probe=(p/"probe-log.txt").read_text().splitlines()
starts=[float(x.split()[0]) for x in probe if "H3451_CARRIER_READY" in x]
ends=[float(x.split()[0]) for x in probe if "RESULT uid=" in x]
times=starts+ends
j["carrier_active_window_epoch"]=times
runner_times=[e["timestamp"] for e in events if e.get("payload","").startswith("h3420/"+nonce+"/") and "timestamp" in e]
j["runner_inside_carrier_window"]=len(times)==2 and len(runner_times)>=3 and min(times)<=min(runner_times)<=max(runner_times)<=max(times)
for role,raw,prefix in [("A",log,"APP_ECHO"),("B",cl,"CLIENT_ECHO")]:
    overlap=[]
    for line in raw.splitlines():
        if prefix+" fullvpn/"+nonce+"/"+role+"/" not in line:continue
        try:t=float(line.split()[0])
        except ValueError:continue
        if times and min(times)<=t<=max(times):overlap.append(line)
    j["app"+role+"_echo_during_runner_window"]=overlap
j["coexistence"]="NOT_PROVEN"
assertions={
 "nonroot_stock_identity":j["sdk"]==30 and j["uid"]>=10000 and j["type"]=="user" and j["tap_setup"]["uid"]==2000 and j["tap_setup"]["requester_uid"]==j["uid"],
 "real_consent":"CONSENT_GRANTED" in log,
 "distinct_uid_same_vpn":j["distinct_uid_same_vpn"] and j["owner_uid"]==j["uid"] and j["full_vpn_active_before_carrier"],
 "actual_ipv4_default_route":j["actual_ipv4_default_route"],
 "owned_inner_A":len(j["appA_echo_ids"])>=3 and set(j["appA_echo_ids"]).issubset(j["appA_tun_ids"]),
 "owned_inner_B":len(j["appB_echo_ids"])>=3 and set(j["appB_echo_ids"]).issubset(j["appB_tun_ids"]),
 "outer_dora_arp_udp":j["native"]["udp_echoes"]==3 and j["native"]["lease_acquired"] and j["native"]["actual_parallel_wait_write"] and all(f"h3420/{nonce}/{k}" in owned for k in range(3)),
 "actual_wlan0_upstream":bool(re.search(r"(?im)^.*(?:current upstream|upstream interface).*wlan0.*$", (p/"tether-during.txt").read_text())),
 "no_cross_capture":not j["outer_token_seen_in_vpn"] and not j["inner_token_seen_at_runner"],
 "both_apps_active_during_outer":j["runner_inside_carrier_window"] and len(j["appA_echo_during_runner_window"])>=3 and len(j["appB_echo_during_runner_window"])>=3,
 "tap_cleanup":j["tap_cleanup"]["owner_cleanup"]=="PASS" and j["tap_cleanup"]["tap_removed"] and j["tap_cleanup"]["flag_restore"]=="OFF_CONFIRMED" and not j["tap_cleanup"]["tracked_after_fd_close"] and j["native"]["owned_fd_closed"] and j["carrier_interface"] not in links,
 "vpn_cleanup":j["vpn_closed"] and j["vpn_tun_removed"] and j["vpn_network_removed"] and j["second_client_stopped"] and j["wifi_still_present"]}
j["acceptance"]=assertions
if all(assertions.values()):j["coexistence"]="PASS_ALL_APP_IPV4_VPN_AND_OUTER_TAP_ON_STOCK_AVD"
(p/"report.json").write_text(json.dumps(j,indent=2)+"\n")
print(json.dumps(j,indent=2))
assert all(assertions.values()),assertions
