import json,os,pathlib,sys
rows=json.loads((pathlib.Path(sys.argv[1])/"client/direct-batch-summary.json").read_text(encoding="utf-8-sig"))["rows"]
contrast=os.environ["H2857_CONTRAST"]
expected=["dual",contrast,contrast,"dual"]
if os.environ["WBD_W3_PAIR_REVERSE"]=="1":expected=[contrast,"dual","dual",contrast]
assert len(rows)==4 and [x["h2857_trial"] for x in rows]==expected
for x in rows:
    assert x["status"]=="MEASURED_EXACT" and "normal_tcp300" in x and not any(k.endswith("error") for k in x),x.get("validation_error")
    assert x["stop"] and x["server"]["stop"] and x["route_cleanup"] and all(y.get("absent") for y in x["route_cleanup"])
    assert x["identity"]["source_sha"]==os.environ["GITHUB_SHA"] and x["server_source_sha"]==os.environ["EXPECTED_LINUX_SHA"]
    assert "routed=1" in x["l4_before_load"],x["l4_before_load"]
    assert x["h2860_arch_override"]==("dual" if x["h2857_trial"]=="dual" else None)
    if os.environ["WBD_W3_NORMAL_TCP300_GE0"]=="1":
        assert x["ge0_delay_arm"]=="forward" and all(v["drops"]==0 for v in x["netem_delta"].values())
    else:
        assert x["ge0_delay_arm"]=="bilateral-ge20" and set(x["netem_delta"])=={"eth0","l4router0"}
        assert all(18<=v<=22 for v in x["netem_observed_drop_pct"].values())
        for stage in ("netem_before","long_qdisc_stable_before_tcp","netem_after"):
            for leaf in x[stage]["qdiscs"].values():
                opt=leaf["options"]
                assert opt["delay"]=={"delay":.2,"jitter":.02,"correlation":.5} and "loss-gemodel" in opt
    assert x["win_placement"]["pinned"]==(x["h2857_trial"]=="pin")
    print("WBD_H2867_TCP300",json.dumps({k:x.get(k) for k in ("direction","mode","h2857_trial","h2860_arch_override","win_placement","win_extra_rx_exercised","normal_tcp300","runner_calibration","combined_cpu_s_per_gib","netem_delta")}),flush=True)
