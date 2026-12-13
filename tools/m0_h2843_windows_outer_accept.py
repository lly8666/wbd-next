"""Independent acceptance: source, direction, qdisc, UDP and original Stop.
Report raw existing sender outer receipts, never conflate with inner retrans.
"""
import json,os,pathlib,re,sys
root=pathlib.Path(sys.argv[1]); mode=sys.argv[2]; direction=sys.argv[3]
rows=json.loads((root/"client/direct-batch-summary.json").read_text(encoding="utf-8-sig"))["rows"]
assert len(rows)==4 and [x["arm"] for x in rows] in (["B","C","C","B"],["C","B","B","C"])
for i,x in enumerate(rows):
    assert x["status"]=="MEASURED_UDP_ACCOUNTED" and x["mode"]==mode and x["direction"]==direction,x.get("status")
    source=os.environ["EXPECTED_PRODUCT_SHA"] if x["arm"]=="B" else os.environ["GITHUB_SHA"]
    assert x["identity"]["source_sha"]==x["server_source_sha"]==source
    assert x["stop"] and x["server"]["stop"] and x["new_rust"] and x["retired_policy"] and not x["health_dead"]
    assert all(t.get("absent") for t in x["route_cleanup"])
    assert x["udp_sender"]["offer_qualified"] and x["udp_up"]["sequence_accounted"]
    assert x["udp_sender"]["sent"]-x["udp_receiver"]["received"]==x["udp_up"]["missing"]
    assert x["udp_up"]["receiver_app_qualified"],x["udp_up"]
    assert set(x["netem_delta"])=={"eth0","ifbwlm0"} and all(v["drops"]==0 for v in x["netem_delta"].values())
    win=(root/"client"/f"case-{i}"/"client.log").read_text(errors="replace")
    lin=(root/"server"/f"case-{i}"/"server.log").read_text(errors="replace")
    assert ("WBD_WINDOWS_GAME_OUTER_REPAIR_EFFECTIVE enabled=1" if mode.startswith("game") else "WBD_WINDOWS_OUTER_REPAIR_EFFECTIVE enabled=1") in win
    assert "WBD_DUAL_RUST_TCP_OWNER_STOP" in lin
    marks={k:[l for l in log.splitlines() if ("OUTER" in l and ("STOP " in l or "REPAIR " in l or "repair_enabled=1" in l))] for k,log in (("windows",win),("linux",lin))}
    # Keep original per-owner counters and directions; Linux Normal may have
    # no final per-cohort sender counters in this shared-server fixture.
    print("WBD_H2843_OUTER_PAIR",json.dumps({"arm":x["arm"],"mode":mode,"direction":direction,"source":source,"udp":x["udp_up"],"combined_cpu_s_per_gib":x.get("combined_cpu_s_per_gib"),"netem":x["netem_delta"],"outer":marks}))
