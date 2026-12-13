"""Independent acceptance of the externally requested H2839 plan.
Reads actual child offer and observed RPS receipts; no product instrumentation.
"""
import json,sys,pathlib
kind,protocol,source,fixture_sha,out=sys.argv[1:]
s=json.loads((pathlib.Path(out)/"summary.json").read_text())
assert s["source_sha"]==source and s["fixture_sha"]==fixture_sha
rows=s["rows"]
assert len(rows)==4 and [x["arm"] for x in rows] in (["B","C","C","B"],["C","B","B","C"])
# Deliberately independent of the generated fixture and its mutable locals.
expected={
    "rps":{"B":(1200,400),"C":(1200,400)},
    "equal-bits":{"B":(1200,200),"C":(600,200)},
    "equal-pps":{"B":(1200,400),"C":(600,200)},
}[kind]
for i,x in enumerate(rows):
    assert x==json.loads((pathlib.Path(out)/f"case-{i}"/"result.json").read_text())
    assert x["capacity_trial"]==kind,(i,x["capacity_trial"],kind)
    size,rate=expected[x["arm"]]
    assert (x["udp_payload_size"],x["udp_offer_target_mbps"])==(size,rate),(i,x["udp_payload_size"],x["udp_offer_target_mbps"],size,rate)
    assert x["udp_offer_target_pps"]==rate*1000000/(8*size)
    assert x["identity"]["source_sha"]==source and all(v==x["identity"] for v in x["endpoint_identities"].values())
    assert x["workload"]==protocol and x["split_trial"]==int(protocol=="mixed")
    if kind=="rps":
        mask=x["router_rps_before"]
        assert mask==x.get("router_rps_after"),(i,mask,x.get("router_rps_after"))
        entries=[line.split() for line in mask.splitlines()]
        assert {q.split("/")[4] for q,m in entries}=={"rc0","rs0"},entries
        assert all(bool(int(m.replace(",",""),16))==(x["arm"]=="C") for q,m in entries),entries
    else:
        assert "router_rps_before" not in x and "router_rps_after" not in x
    assert x["status"] in ("MEASURED_EXACT","MEASURED_UDP_ACCOUNTED"),(i,x["status"],x.get("error"))
    assert x["udp_sender"]["size"]==x["udp_receiver"]["size"]==size and x["udp_sender"]["target_mbps"]==rate
    assert x["udp_sender"]["offer_qualified"] and x["udp_up"]["receiver_app_qualified"]
    assert x["client_outer_receipt"]["repair_enabled"]==1 and len(x["split_receipts"])==2 and "host_network_after" in x
print("WBD_H2839_PLAN_AND_BUSINESS_EXACT",json.dumps([{k:x.get(k) for k in ("arm","status","capacity_trial","udp_payload_size","udp_offer_target_pps","business_mbps","mixed_accounted","udp_up","product_cpu_s","cpu_s_per_business_gib","outer_link_delta","netem_delta","router_rps_before","router_rps_after")} for x in rows]))
