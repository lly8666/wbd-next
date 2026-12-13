"""Raw fixture evidence, including observed Linux sender repeats and explicit
unknown Win socket-drop state. Exact delivery is a separate end-to-end result.
Capture is diagnostic and may perturb performance. Never claim auth acceptance.
"""
import json,os,pathlib,re,sys
from m0_h2830_outer_arrival import read_pcap
root=pathlib.Path(sys.argv[1]);mode=sys.argv[2];direction=sys.argv[3];rate=int(sys.argv[4])
rows=json.loads((root/"client/direct-batch-summary.json").read_text(encoding="utf-8-sig"))["rows"]
assert len(rows)==4 and [x["arm"] for x in rows] in (["B","C","C","B"],["C","B","B","C"])
reports=[]
for i,x in enumerate(rows):
    sd=root/"server"/f"case-{i}";cd=root/"client"/f"case-{i}"
    source=os.environ["EXPECTED_PRODUCT_SHA"] if x["arm"]=="B" else os.environ["EXPECTED_CANDIDATE_SHA"]
    assert x["identity"]["source_sha"]==x["server_source_sha"]==source
    assert x["mode"]==mode and x["direction"]==direction and x["rate_mbps"]==rate
    assert x["stop"] and x["server"]["stop"] and x["new_rust"] and x["retired_policy"] and not x["health_dead"]
    assert all(t.get("absent") for t in x["route_cleanup"])
    a=x["udp_sender"];b=x["udp_receiver"];u=x["udp_up"]
    assert a["target_mbps"]==rate and a["offer_qualified"] and u["sequence_accounted"]
    assert a["sent"]-b["received"]==u["missing"]
    assert set(x["netem_delta"])=={"eth0","ifbwlm0"}
    win=(cd/"client.log").read_text(errors="replace");lin=(sd/"server.log").read_text(errors="replace")
    assert ("WBD_WINDOWS_GAME_OUTER_REPAIR_EFFECTIVE enabled=1" if mode.startswith("game") else "WBD_WINDOWS_OUTER_REPAIR_EFFECTIVE enabled=1") in win
    assert "WBD_DUAL_RUST_TCP_OWNER_STOP" in lin
    marks={k:[l for l in log.splitlines() if ("OUTER" in l and ("STOP " in l or "REPAIR " in l or "repair_enabled=1" in l))] for k,log in (("windows",win),("linux",lin))}
    trace=None
    if not mode.startswith("game") and direction=="down":
        log=(sd/"batch-outer-tap.log").read_text(errors="replace")
        m=re.search(r"(\d+) packets dropped by kernel",log)
        seen=set();repeats=unique_bytes=repeat_bytes=0
        for t,k in read_pcap(sd/"outer-tx.pcap"):
            if k in seen:repeats+=1;repeat_bytes+=k[-1]
            else:seen.add(k);unique_bytes+=k[-1]
        trace=dict(capture_kernel_drops=int(m[1]) if m else None,unique_payload_records=len(seen),observed_repeat_records=repeats,first_payload_bytes=unique_bytes,repeat_payload_bytes=repeat_bytes,scope="eth0 egress TCP tuple/seq/length, including startup; not authenticated receipt or exact product counter")
        assert trace["capture_kernel_drops"]==0 and len(seen)>1000,trace
    report=dict(arm=x["arm"],source=source,mode=mode,direction=direction,rate=rate,udp=u,combined_cpu_s_per_gib=x.get("combined_cpu_s_per_gib"),netem=x["netem_delta"],outer=marks,trace=trace,host_cold=json.loads((cd/"cold-windows.json").read_text()),guest_cold=json.loads((sd/"cold-guest.json").read_text()),delivery_exact=u["missing"]==0,receiver_socket_census=b["socket_drops"],valid_zero_loss_path=all(v["drops"]==0 for v in x["netem_delta"].values()) and u["missing"]==0 and b["socket_drops"] in (0,None))
    reports.append(report)
    print("WBD_H2847_PAIR",json.dumps(report),flush=True)
(root/"h2847-report.json").write_text(json.dumps(reports,indent=2))
assert all(x["status"]=="MEASURED_UDP_ACCOUNTED" for x in rows)
# Do not substitute Windows unknown socket census with zero. Exact app
# delivery can prove no measured missing datagrams, not local drop count.
assert all(x["valid_zero_loss_path"] for x in reports),"not an exact GE0 delivered pair; retain raw evidence"
