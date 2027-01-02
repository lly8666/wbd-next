#!/usr/bin/env python3
import json, pathlib, sys
p=pathlib.Path(sys.argv[1])
api=int(sys.argv[2])
def load(name):
    lines=(p/(name+".log")).read_text(errors="replace").splitlines()
    q=[x.split("=",1)[1] for x in lines if x.startswith("WBD_ROOTLESS_PROBE_JSON=")]
    assert len(q)==1,(name,"missing/duplicate completed report",lines[-20:])
    j=json.loads(q[0])
    assert j["schema"]==1 and j["uid"]==2000 and j["sdk"]==api and j["type"]=="user",j
    assert j["upstream_forwarding"]=="NOT_TESTED" and j["wbd_transport"]=="NOT_TESTED",j
    assert j["verdict"] not in ("NOT_NONROOT_SHELL","PROBE_ERROR"),j
    if j["tap"]=="CREATED":
        assert j.get("fd_close")=="OK" and j.get("tap_removed") is True,j
    if j["dhcp_roundtrip"]=="PASS_MATCHED_OFFER":
        assert j["tap"]=="CREATED" and j["virtual_tether"]=="STARTED",j
    return j
a,b=load("read-only"),load("active")
assert a["mode"]=="read_only" and a["tap"]=="NOT_RUN" and b["mode"]=="isolated_active",(a,b)
report={"source_sha":sys.argv[3],"api":api,"diagnostic_completed":True,"read_only":a,"active":b}
(p/"report.json").write_text(json.dumps(report,indent=2)+"\n")
lines=(p/"instrumentation.log").read_text(errors="replace").splitlines()
ctl=[x.split("WBD_ROOTLESS_PROBE_JSON=",1)[1] for x in lines if "WBD_ROOTLESS_PROBE_JSON=" in x]
if len(ctl)==1:
    j=json.loads(ctl[0])
    assert j["execution"]=="AUTHORIZED_INSTRUMENTATION" and j["uid"]>=10000 and j["sdk"]==api,j
    if j["tap"]=="CREATED":
        assert j.get("fd_close")=="OK" and j.get("tap_removed") is True,j
    report["instrumentation_control"]=j
else:
    report["instrumentation_control"]={"status":"NO_COMPLETE_JSON","details":lines[-20:]}
(p/"report.json").write_text(json.dumps(report,indent=2)+"\n")
print(json.dumps(report,indent=2))
