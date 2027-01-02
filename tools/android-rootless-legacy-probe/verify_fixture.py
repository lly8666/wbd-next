#!/usr/bin/env python3
import json,pathlib,sys
p=pathlib.Path(sys.argv[1]);api=int(sys.argv[2])
lines=(p/"probe.log").read_text(errors="replace").splitlines()
q=[x.split("=",1)[1] for x in lines if x.startswith("WBD_LEGACY_ETHERNET_JSON=")]
assert len(q)==1,(lines[-20:])
j=json.loads(q[0])
assert j["api"]==api and j["type"] in ("user","userdebug","eng") and j["uid"]==2000,j
assert j["upstream_forwarding"]=="NOT_TESTED" and j["wbd_transport"]=="NOT_TESTED",j
assert j["verdict"] not in ("NOT_NONROOT_SHELL","PROBE_ERROR"),j
if j["tap"]=="CREATED":
    assert j["tap_removed"] is True and j["fd_close"]=="OK",j
if j.get("include_test_interfaces")=="ON":
    assert j["include_test_interfaces_restored"]=="OFF",j
if j["dhcp_roundtrip"]=="PASS_MATCHED_OFFER":
    assert j["ethernet_mode"]=="OWN_TAP_SELECTED" and j["ethernet_tether"]=="STARTED" and j["own_tap_tethered"] is True and j["own_tap_untethered"] is True,j
j["source_sha"]=sys.argv[3]; j["image"]=sys.argv[4]; j["classification"]=("PRODUCTION_STYLE_USER" if j["type"]=="user" else "DEBUG_COMPARISON_ONLY")
(p/"report.json").write_text(json.dumps(j,indent=2)+"\n")
print(json.dumps(j,indent=2))
