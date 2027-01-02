import json,pathlib,sys
p=pathlib.Path(sys.argv[1]);lines=(p/"probe.log").read_text(errors="replace").splitlines()
matches=[x.split("=",1)[1] for x in lines if x.startswith("H3420_SIM_JSON=")];assert len(matches)==1,lines
j=json.loads(matches[0]);assert j["sdk"]==36 and j["uid"]==2000 and j["type"]=="user" and j["CapEff"]=="0000000000000000" and j["CapPrm"]=="0000000000000000",j
assert j["wbd_transport"]=="NOT_TESTED",j
if j["tap"]=="CREATED": assert j["tap_removed"] is True and j["fd_close"]=="OK" and j["tap_name"] not in (p/"links-after.txt").read_text(),j
if j.get("upstream_test_iface"):
    assert j["test_tun_removed"] and j["test_tun_close"]=="OK" and j["upstream_test_iface"] not in (p/"links-after.txt").read_text(),j
if j.get("upstream_test_network"): assert j["test_network_teardown"]=="SENT",j
if j.get("exact_test_upstream_selected"): assert j["test_preference_restored"],j
if j["upstream_forwarding"]=="PASS_3_TEST_TUN_UDP_ECHOES":
    assert j["exact_test_upstream_selected"] and j["dhcp_roundtrip"]=="PASS_DORA_MATCHED_ACK" and j["udp_reply_ids"]==[0,1,2]
    nonce=(p/"nonce.txt").read_text().strip()
    unique={e["payload"] for e in j["test_tun_receipts"] if e["reply"] and e["src"]=="198.51.100.1" and e["dst"]=="198.51.100.2" and e["ttl"]==63}
    assert all(f"h3420/{nonce}/{i}" in unique for i in range(3)),j
j["source_sha"]=sys.argv[2];(p/"report.json").write_text(json.dumps(j,indent=2)+"\n");print(json.dumps(j,indent=2))
