import json,pathlib,sys
p=pathlib.Path(sys.argv[1]);r=json.loads((p/"client/direct-batch-summary.json").read_text(encoding="utf-8-sig"))["rows"]
assert len(r)==2 and {x["ge0_delay_arm"] for x in r}=={"jitter20","constant"}
for x in r:
    assert x["status"]=="MEASURED_EXACT" and "normal_tcp300" in x and not any(k.endswith("error") for k in x),x.get("validation_error")
    assert x["stop"] and x["server"]["stop"] and x["route_cleanup"] and all(y.get("absent") for y in x["route_cleanup"])
    assert x["identity"]["source_sha"]==x["server_source_sha"]=="0f22be9af93d34105687523335d97f819e0254ea"
    print("WBD_H2849_TCP300",json.dumps({k:x.get(k) for k in ("direction","mode","ge0_delay_arm","normal_tcp300","runner_calibration","combined_cpu_s_per_gib","netem_delta")}),flush=True)
