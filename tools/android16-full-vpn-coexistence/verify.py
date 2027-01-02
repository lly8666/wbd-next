import json,pathlib,sys,re
p=pathlib.Path(sys.argv[1])
nonce=(p/"nonce.txt").read_text().strip()
lines=(p/"probe.log").read_text(errors="replace").splitlines()
matches=[s.split("=",1)[1] for s in lines if s.startswith("H3420_JSON=")]
assert len(matches)==1,lines
j=json.loads(matches[0]);j["source_sha"]=sys.argv[2];j["scope"]="all-app IPv4 VPN with two ordinary apps and exact owned UDP target"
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
j["actual_ipv4_default_route"]=bool(net and any("network{"+net.group(1)+"}" in line and "0.0.0.0/0" in line and "TRANSPORT" not in line[:20] for line in before.splitlines()))
# In addition to actual network state, require distinct owner and second app UIDs on same VPN.
j["distinct_uid_same_vpn"]=bool(owner and net and client and owner.group(1)!=client.group(3) and net.group(1)==client.group(1) and net.group(2)==client.group(2))
times=[e["timestamp"] for e in events if e.get("payload","").startswith("h3420/"+nonce+"/") and "timestamp" in e]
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
 "nonroot_stock_identity":j["sdk"]==36 and j["uid"]==2000 and j["type"]=="user" and j["CapEff"]=="0000000000000000" and j["CapPrm"]=="0000000000000000",
 "real_consent":"CONSENT_GRANTED" in log,
 "distinct_uid_same_vpn":j["distinct_uid_same_vpn"],
 "actual_ipv4_default_route":j["actual_ipv4_default_route"],
 "owned_inner_A":len(j["appA_echo_ids"])>=3 and set(j["appA_echo_ids"]).issubset(j["appA_tun_ids"]),
 "owned_inner_B":len(j["appB_echo_ids"])>=3 and set(j["appB_echo_ids"]).issubset(j["appB_tun_ids"]),
 "outer_dora_arp_udp":j["upstream_forwarding"]=="PASS_3_INDEPENDENT_RUNNER_UDP_ECHOES" and j["dhcp_roundtrip"]=="PASS_DORA_MATCHED_ACK" and bool(j.get("gateway_mac")) and j.get("udp_reply_ids")==[0,1,2] and all(f"h3420/{nonce}/{k}" in owned for k in range(3)),
 "actual_wlan0_upstream":j.get("tethering_upstream_iface")=="wlan0",
 "no_cross_capture":not j["outer_token_seen_in_vpn"] and not j["inner_token_seen_at_runner"],
 "both_apps_active_during_outer":bool(j["appA_echo_during_runner_window"] and j["appB_echo_during_runner_window"]),
 "tap_cleanup":j.get("stop_confirmed_no_tethered_iface") is True and j.get("tap_present_after_stop_before_close") is True and j.get("tap_removed") is True and j.get("fd_close")=="OK" and j.get("tap_name","missing") not in links,
 "vpn_cleanup":j["vpn_closed"] and j["vpn_tun_removed"] and j["vpn_network_removed"] and j["second_client_stopped"] and j["wifi_still_present"]}
j["acceptance"]=assertions
if all(assertions.values()):j["coexistence"]="PASS_ALL_APP_IPV4_VPN_AND_OUTER_TAP_ON_STOCK_AVD"
(p/"report.json").write_text(json.dumps(j,indent=2)+"\n")
print(json.dumps(j,indent=2))
assert all(assertions.values()),assertions
