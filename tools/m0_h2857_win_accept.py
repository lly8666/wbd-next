import json,os,pathlib,sys
rows=json.loads((pathlib.Path(sys.argv[1])/"client/direct-batch-summary.json").read_text(encoding="utf-8-sig"))["rows"]
contrast=os.environ["H2857_CONTRAST"]
expected=["dual",contrast,contrast,"dual"]
if os.environ["WBD_W3_PAIR_REVERSE"]=="1":expected=[contrast,"dual","dual",contrast]
assert len(rows)==4 and [x["h2857_trial"] for x in rows]==expected
for x in rows:
    assert x["status"]=="MEASURED_EXACT" and "normal_tcp300" in x and not any(k.endswith("error") for k in x),x.get("validation_error")
    assert x["stop"] and x["server"]["stop"] and x["route_cleanup"] and all(y.get("absent") for y in x["route_cleanup"])
    assert x["identity"]["source_sha"]==x["server_source_sha"]=="bf3c574d9994b7a8c83e84d43008249bb08c60ee"
    assert x["ge0_delay_arm"]=="forward" and all(v["drops"]==0 for v in x["netem_delta"].values())
    assert x["win_placement"]["pinned"]==(x["h2857_trial"]=="pin")
    print("WBD_H2857_TCP300",json.dumps({k:x.get(k) for k in ("direction","mode","h2857_trial","win_placement","win_extra_rx_exercised","normal_tcp300","runner_calibration","combined_cpu_s_per_gib","netem_delta")}),flush=True)
