import json,pathlib,sys
p=pathlib.Path(sys.argv[1])
def result(fname,prefix):
    vals=[x.split("=",1)[1] for x in (p/fname).read_text(errors="replace").splitlines() if x.startswith(prefix)]
    assert len(vals)==1,vals
    return json.loads(vals[0])
stock=result("h3439-probe.log","WBD_ROOTLESS_PROBE_JSON=")
j=result("probe.log","H3445_JSON=")
assert j["sdk"]==35 and j["uid"]==2000 and j["type"]=="user" and j["fingerprint"].endswith("user/release-keys"),j
assert j["CapEff"]=="0000000000000000" and j["CapPrm"]=="0000000000000000" and j["caller_attribution_matches_uid"],j
assert stock["uid"]==2000 and stock["sdk"]==35 and stock["caller_attribution_matches_uid"],stock
events=[json.loads(s) for s in (p/"runner-endpoint.jsonl").read_text().splitlines() if s.startswith("{")]
nonce=(p/"nonce.txt").read_text().strip()
owned={e["payload"] for e in events if e["event"]=="rx_and_reply"}
if j.get("runner_control_before"):assert f"control/{nonce}" in owned
if j.get("virtual_api")=="AVAILABLE":
    assert stock["verdict"]=="LOCAL_VIRTUAL_LINK_PASS_UPSTREAM_UNTESTED" and stock["tap_removed"],stock
    assert j.get("tap")=="CREATED" and j["tap_removed"] and j["fd_close"]=="OK",j
    assert j.get("local_link")=="PASS_DORA_AND_GATEWAY_ARP" and j["own_tap_tethered"],j
    assert j["stop_request"]=="SENT" and j["stop_confirmed_no_tethered_iface"] and j["tap_present_after_stop_before_close"],j
    assert j["tap_name"] not in (p/"links-after.txt").read_text(),j
    if j["upstream_forwarding"]=="PASS_3_INDEPENDENT_RUNNER_UDP_ECHOES":
        assert j["dhcp_roundtrip"]=="PASS_DORA_MATCHED_ACK" and j["udp_reply_ids"]==[0,1,2] and all(f"h3445/{nonce}/{i}" in owned for i in range(3)),j
else:
    assert j["verdict"]=="NAMED_VIRTUAL_UNAVAILABLE_IN_STOCK_BUILD",j
    assert stock["tap"]=="NOT_RUN" and j["tap"]=="NOT_RUN",stock
j["runner_unique_payloads"]=sorted(owned);j["runner_receipts"]=events;j["source_sha"]=sys.argv[2]
(p/"report.json").write_text(json.dumps(j,indent=2)+"\n")
print(json.dumps({"h3439":stock,"h3445":j},indent=2))
