import json,pathlib,sys
p=pathlib.Path(sys.argv[1])
text=(p/"probe.log").read_text()
rows=[x.split("=",1)[1] for x in text.splitlines() if x.startswith("H3442_JSON=")]
assert len(rows)==1,text
j=json.loads(rows[0]);j["source_sha"]=sys.argv[2]
j["host_namespace_removed"]=(p/"host-cleanup.txt").read_text().strip()=="REMOVED"
j["host_namespace_isolated"]=(p/"host-isolation.txt").read_text().strip()=="NO_UPLINK_TWO_OWNED_TAPS_LOOPBACK_ONLY"
assert j["host_namespace_removed"] and j["host_namespace_isolated"],j
assert j["uid"]==2000 and j["sdk"]==29 and j["type"]=="user" and j["CapPrm"]==j["CapEff"]=="0000000000000000",j
if "on_sysctl" in j or "flag_stop" in j:
    j["result"]="ACTIVE_TRIAL_"+j.get("forwarding_verdict","UNQUALIFIED")
    ok=j.get("resource_state_restored") and j.get("flag_stop")=="OK"
elif "pair_added" in j:
    j["result"]="PAIR_ONLY_NOT_FORWARDING_PROVEN";ok=j.get("resource_state_restored")
else:
    j["result"]="READONLY_GATE_STOP_WITHOUT_GLOBAL_CHANGE";ok=j.get("after_requester_nonempty") is False and j.get("after_sharing") is False
(p/"report.json").write_text(json.dumps(j,indent=2)+"\n");print(json.dumps(j,indent=2));assert ok,j
