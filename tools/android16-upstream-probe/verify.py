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
j["source_sha"]=sys.argv[2]
(p/"report.json").write_text(json.dumps(j,indent=2)+"\n")
print(json.dumps(j,indent=2))
