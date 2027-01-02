import json, pathlib, sys
p=pathlib.Path(sys.argv[1])
lines=(p/"probe.log").read_text(errors="replace").splitlines()
q=[x.split("=",1)[1] for x in lines if x.startswith("WBD_Q_INVENTORY_JSON=")]
assert len(q)==1,lines[-20:]
j=json.loads(q[0])
assert j["api"]==29 and j["uid"]==2000 and j["build_type"]=="user",j
assert j["verdict"]!="PROBE_ERROR",j
if j.get("tap_valid"):
    assert j["tap_removed"] is True and j["tap_fd_close"]=="OK",j
a=j.get("read_only",{})
for k,b in [("forwarding_state","forwarding_after"),("sharing_state","sharing_after"),("shared_interfaces","interfaces_after")]:
    if a.get(k,{}).get("status")=="OK" and a.get(b,{}).get("status")=="OK": assert a[k]["value"]==a[b]["value"],j
j["source_sha"]=sys.argv[3];(p/"report.json").write_text(json.dumps(j,indent=2)+"\n")
print(json.dumps(j,indent=2))
