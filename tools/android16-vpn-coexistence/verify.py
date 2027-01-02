import json,pathlib,sys
p=pathlib.Path(sys.argv[1])
lines=(p/"probe.log").read_text(errors="replace").splitlines()
matches=[s.split("=",1)[1] for s in lines if s.startswith("H3420_JSON=")]
assert len(matches)==1,lines
j=json.loads(matches[0])
assert j["sdk"]==36 and j["uid"]==2000 and j["type"]=="user" and j["CapEff"]=="0000000000000000" and j["CapPrm"]=="0000000000000000",j
assert j["wbd_transport"]=="NOT_TESTED",j
if j["tap"]=="CREATED":
    assert j["tap_removed"] is True and j["fd_close"]=="OK",j
    assert j["tap_name"] not in (p/"links-after.txt").read_text(),j
events=[json.loads(s) for s in (p/"runner-endpoint.jsonl").read_text().splitlines() if s.startswith("{")]
nonce=(p/"nonce.txt").read_text().strip()
owned={e["payload"] for e in events if e["event"]=="rx_and_reply"}
if j.get("runner_control_before"): assert f"control/{nonce}" in owned
if j["upstream_forwarding"]=="PASS_3_INDEPENDENT_RUNNER_UDP_ECHOES":
    assert j["dhcp_roundtrip"]=="PASS_DORA_MATCHED_ACK" and j["udp_reply_ids"]==[0,1,2]
    assert all(f"h3420/{nonce}/{i}" in owned for i in range(3))
    assert j["stop_request"]=="SENT" and j["stop_confirmed_no_tethered_iface"] and j["tap_present_after_stop_before_close"],j
    assert j["tethering_upstream_iface"] and j["tethering_upstream_iface"]!=j["tap_name"],j
j["runner_unique_payloads"]=sorted(owned)
j["runner_receipts"]=events
import re
log=(p/"vpn-log.txt").read_text()
assert "CONSENT_GRANTED" in log and "VPN_ESTABLISHED uid=" in log and "APP_VPN_NETWORK " in log and "VPN_CLOSED" in log,log[-4000:]
assert not any(e["event"]=="unexpected_vpn_payload" for e in events),events
assert "OUTER_CAPTURED" not in log
assert "STOP_ACTIVITY_CALL true" in log or "SENDER_DONE_SELF_STOP" in log,log[-4000:]
match=re.search(r"APP_VPN_NETWORK \d+ iface=([A-Za-z0-9_.-]+)",log)
assert match and match.group(1)!="null",log[:2000]
j["vpn_tun_iface"]=match.group(1)
assert not re.search(r"(?m)^\d+: "+re.escape(match.group(1))+r":",(p/"links-after-vpn-stop.txt").read_text()),"VPN interface leaked"
assert "APP_ECHO vpn/"+nonce+"/" in (p/"vpn-before.txt").read_text(), "no app TUN echo before test"
assert "APP_ECHO vpn/"+nonce+"/" in (p/"vpn-after.txt").read_text(), "no app TUN echo after test"
tun=set(re.findall(r"TUN_RX vpn/"+nonce+r"/(\d+)",log))
app=set(re.findall(r"APP_ECHO vpn/"+nonce+r"/(\d+)",log))
j["vpn_app_echo_ids"]=sorted(app,key=int);j["vpn_tun_read_ids"]=sorted(tun,key=int)
assert app and app.issubset(tun) and len(app)>=3,j
assert "NetworkAgentInfo" in (p/"connectivity-before.txt").read_text()
if j["upstream_forwarding"]=="PASS_3_INDEPENDENT_RUNNER_UDP_ECHOES":
    assert j["tethering_upstream_iface"]=="wlan0",j
    # Compare monotonic ordering by AVD wallclock timestamps vs runner timestamps only if clocks agree.
    times=[e["timestamp"] for e in events if e.get("payload","").startswith("h3420/")]
    overlap=[]
    for line in log.splitlines():
        if "APP_ECHO vpn/"+nonce+"/" not in line:continue
        try:t=float(line.split()[0])
        except ValueError:continue
        if min(times)<=t<=max(times):overlap.append(line)
    j["vpn_echo_during_outer_runner_window"]=overlap
    assert overlap, "no app echo in runner receipt window; cannot claim coexisting payloads"
    j["coexistence"]="PASS_REAL_CONSENT_OWN_APP_VPN_AND_OUTER_TAP"
else:j["coexistence"]="NOT_PROVEN"
j["source_sha"]=sys.argv[2]
(p/"report.json").write_text(json.dumps(j,indent=2)+"\n")
print(json.dumps(j,indent=2))
