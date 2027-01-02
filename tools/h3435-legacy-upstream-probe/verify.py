import json,pathlib,sys,re
p=pathlib.Path(sys.argv[1]); api=int(sys.argv[2]); source=sys.argv[3]
lines=(p/"probe.log").read_text(errors="replace").splitlines()
matches=[s.split("=",1)[1] for s in lines if s.startswith("H3435_JSON=")]
assert len(matches)==1,lines
j=json.loads(matches[0])
assert j["api"]==api and j["uid"]==2000 and j["type"]=="user" and j["identity_matches"],j
assert not j["permissions"]["NETWORK_STACK"] and j["wbd_transport"]=="NOT_TESTED",j
events=[json.loads(s) for s in (p/"runner-endpoint.jsonl").read_text().splitlines() if s.startswith("{")]
nonce=(p/"nonce.txt").read_text().strip()
owned={e["payload"] for e in events if e["event"]=="rx_and_reply"}
if j.get("runner_control_before"):assert f"control/{nonce}" in owned
if j.get("tap")=="CREATED":
    assert j["tap_removed"] and j["fd_close"]=="OK" and j["tap_name"] not in (p/"links-after.txt").read_text(),j
    after=(p/"ethernet-after.txt").read_text()
    assert not re.search(r"(?m)^\s*testtap\d+:",after),after
    before=(p/"ethernet-before.txt").read_text()
    for field in ("Ethernet interface name filter","Default interface","Default interface mode","Interface used for tethering","Tethering interface mode","Tethered interface requests"):
        pattern=rf"(?m)^\s*{re.escape(field)}:.*$"
        assert re.findall(pattern,before)==re.findall(pattern,after),(field,j)
if j.get("ethernet_tether")=="STARTED":
    assert j["stop_request"]=="SENT" and j["own_tap_untethered"] and j["event_unregister"]=="OK" and j["request_release"]=="OK" and j["tracked_before_close"] and not j["tracked_after_fd_close_while_on"] and j["include_test_interfaces_restored"]=="OFF",j
j["runner_unique_payloads"]=sorted(owned);j["runner_receipts"]=events;j["source_sha"]=source
(p/"report.json").write_text(json.dumps(j,indent=2)+"\n")
print(json.dumps(j,indent=2))
assert j["verdict"]=="LEGACY_DEFAULT_WLAN0_UDP_PASS" and j["default_iface"]=="wlan0" and j["tethering_upstream_iface"]=="wlan0",j
assert j["dhcp_roundtrip"]=="PASS_DORA_MATCHED_ACK" and j["udp_reply_ids"]==[0,1,2] and all(f"h3435/{nonce}/{i}" in owned for i in range(3)),j
