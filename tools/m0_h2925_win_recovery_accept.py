"""Read actual same-binary recovery receipts, not requested environment."""
import json,os,pathlib,re,sys
def recovery_readback(row,windows,linux):
    observed={}
    for role,raw in (("client",windows),("server",linux)):
        last={m[0]:list(map(int,m[1:])) for m in re.findall(r"WBD_M0_RECOVERY_PROGRESS leg="+role+r"-middle id=(\d+) first=(\d+) extra=(\d+) deferred=(\d+) converted=(\d+)",raw)}
        assert bool(last)==(row["recovery"]==9),(role,row["recovery"],last)
        assert all(e*10<=f for f,e,_,_ in last.values()),last
        terminal=set(re.findall(r"WBD_M0_TCP_FLOW_(?:FINAL|STOP) wall_ns=\d+ id=(\d+) leg="+role+r"-middle",raw))
        if last:assert set(last)<=terminal,(role,last,terminal)
        first=sum(v[0] for v in last.values());extra=sum(v[1] for v in last.values())
        tcp={}
        for m in re.finditer(r"WBD_M0_TCP_INFO [^\n]*?leg="+role+r"-middle id=(\d+)[^\n]*?info=TcpInfo \{([^\n]+)\}",raw):
            fields=dict(re.findall(r"(\w+): (\d+)",m[2]))
            if "timeouts" in fields:tcp[m[1]]=int(fields["timeouts"])
        assert tcp,(role,"missing TCP samples")
        observed[role]={"flows":last,"first":first,"extra":extra,"last_observed_rto":sum(tcp.values())}
    monitor=re.findall(r"WBD_M0_TCP_MONITOR_STOP captured=(\d+) skipped=(\d+) capacity=32768 after_owner_exit=true",windows)
    assert monitor and all(int(c)>0 and int(s)==0 for c,s in monitor),monitor
    if row["recovery"]==9:
        sender="client" if row["direction"]=="up" else "server"
        assert observed[sender]["first"]>=row["normal_tcp300"]["received_bytes"],observed
    return observed

def main():
    rows=json.loads((pathlib.Path(sys.argv[1])/"client/direct-batch-summary.json").read_text(encoding="utf-8-sig"))["rows"]
    expected=[9,0,0,9] if os.environ["WBD_W3_PAIR_REVERSE"]=="1" else [0,9,9,0]
    assert len(rows)==4 and [x["recovery"] for x in rows]==expected
    loss=int(os.environ["WBD_W3_WEAK_LOSS"])
    for x in rows:
        assert x["status"]=="MEASURED_EXACT" and "normal_tcp300" in x and not any(k.endswith("error") for k in x),x.get("validation_error")
        assert x["stop"] and x["server"]["stop"] and x["route_cleanup"] and all(y.get("absent") for y in x["route_cleanup"])
        assert x["identity"]==rows[0]["identity"] and x["identity"]["source_sha"]==os.environ["EXPECTED_PRODUCT_SHA"]
        assert x["server"]["server_identity"]["sha256"]==rows[0]["server"]["server_identity"]["sha256"]
        assert x["server_source_sha"]==os.environ["EXPECTED_LINUX_SHA"]
        assert "routed=1" in x["l4_before_load"] and x["h2857_trial"]=="w1q" and x["h2860_arch_override"] is None
        assert not x["win_placement"]["pinned"] and x["win_placement"]["tids"]["TX"]==x["win_placement"]["tids"]["RX"]
        assert set(x["netem_delta"])=={"eth0","l4router0"}
        assert x["recovery_readback"] and x["combined_cpu_s_per_gib"]>0
        if loss==0:
            assert x["ge0_delay_arm"]=="forward" and all(v["drops"]==0 for v in x["netem_delta"].values())
        else:
            assert x["ge0_delay_arm"]=="bilateral-ge"+str(loss)
            assert all(abs(v-loss)<=max(1.5,loss*.1) for v in x["netem_observed_drop_pct"].values()),x["netem_observed_drop_pct"]
            for stage in ("netem_before","long_qdisc_stable_before_tcp","netem_after"):
                for leaf in x[stage]["qdiscs"].values():
                    opt=leaf["options"]
                    assert opt["delay"]=={"delay":.2,"jitter":.02,"correlation":.5} and "loss-gemodel" in opt
        print("WBD_H2925_TCP300",json.dumps({k:x.get(k) for k in ("direction","mode","recovery","recovery_readback","normal_tcp300","runner_calibration","combined_cpu_s_per_gib","netem_delta")}),flush=True)
if __name__=="__main__":main()
