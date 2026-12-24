"""Same binary, same runner, Normal TCP with sparse UDP competing for the TUN."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

import m0_h2974_mixed as mixed
from m0_h2974_mixed import h

def main():
    root = Path("live-bundle").resolve()
    subprocess.run(["sha256sum", "-c", "SHA256SUMS"], cwd=root, check=True)
    source = json.loads((root / "manifest.json").read_text())["source_sha"]
    assert source == os.environ["GITHUB_SHA"]
    trial = os.getenv("P1_CASE","gso")
    flags = {"relay":"WBD_P11_RELAY", "buffer":"WBD_P13_BUFFER", "socket":"WBD_P14_SOCKET"}
    assert trial in (*flags,"gso","combined")
    loss = 20 if mixed.MODE=="fixed" else 0
    if loss:
        os.environ["WBD_P1_GE20_BOUNDED_WRITER"]="1"
        os.environ["WBD_P1_GE_FROM_SYN"]="1"
        os.environ["WBD_M0_ACK_PROBE"]="2"  # one snapshot per second in both arms
    enabled = set(flags) if trial=="combined" else {trial}
    if mixed.DIRECTION=="up": enabled.discard("socket")
    assert mixed.MODE in ("normal","fixed") and mixed.DIRECTION in ("up","down")
    assert os.getenv("P1_ORDER","AB") in ("AB","BA")
    assert not any(n in h.run("ip", "netns", "list").split() for n in h.N)
    rows = []
    try:
        mixed.prepare()
        with tempfile.TemporaryDirectory(prefix="p1-cold-") as tmp:
            d = Path(tmp)
            (d/"route-key.hex").write_text(hashlib.sha256(os.urandom(32)).hexdigest()+"\n")
            (d/"users.json").write_text(json.dumps({"bench":"DUAL-TCP-FIXTURE"}))
            h.run("openssl","req","-x509","-newkey","rsa:2048","-sha256","-days","1","-nodes",
                  "-out",d/"cert.pem","-keyout",d/"key.pem","-subj","/CN=wbd-h2228.example.test",
                  "-addext","subjectAltName=DNS:wbd-h2228.example.test")
            for f in ("route-key.hex","users.json","key.pem"):
                (d/f).chmod(0o600)
            for index, arm in enumerate(os.environ.get("P1_ORDER","AB")):
                assert arm in ("A","B")
                mixed.ROOTS[arm]=root
                for key,name in flags.items():
                    os.environ[name] = str(int(key in enabled and arm == "B"))
                gso = arm == "B" and trial == "gso"
                r=mixed.arm(index,arm,loss,d,tun_gso=gso)
                witness = {}
                case=h.O/f"{index:02}-{arm}-ge{loss}"
                assert r["status"]=="MEASURED" and r["tcp_exact"] and r["tcp_tx"]["sent"]>0, r.get("error")
                assert not any(r["app_exit_codes"]) and not r.get("stop_errors")
                rates,info={},{}
                for dev in ("rs0","rc0"):
                    before,after=r["qdisc_before"][dev],r["qdisc_after"][dev]
                    drops=after["drops"]-before["drops"]
                    sent=after["packets"]-before["packets"]
                    if loss:
                        for snap in (before,after):
                            opts=snap["options"]
                            assert opts["delay"]["delay"]==0.2 and opts["delay"]["jitter"]==0.02 and "loss-gemodel" in opts, opts
                        assert drops>0 and sent>0
                    rates[dev]=100*drops/(sent+drops) if sent+drops else None
                for role in ("server","client"):
                    log=(case/f"{role}.log").read_text(errors="replace")
                    assert "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log
                    match=re.search(r"WBD_P1_TUN_RX_STOP frames=(\d+) aggregates=(\d+) segments=(\d+) rejected=(\d+)",log)
                    if loss:
                        marker="V4_PUBLIC_FEC2_READBACK role=client" if role=="client" else "V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server"
                        assert any(all(v in line for v in (marker,"mode=fixed","profile=6","applied=1","pending=false")) for line in log.splitlines()),role
                        info[role]=mixed.app.tcp_last(log,role)
                    for key,name in flags.items():
                        if name+" " in log:
                            assert arm=="B" and key in enabled
                            line=next(line for line in log.splitlines() if name+" " in line)
                            witness.setdefault(role,{}).update((k,int(v)) for k,v in re.findall(r"(\w+)=(\d+)",line))
                    if role=="client" and gso:
                        assert match, "candidate did not run"
                        frames,groups,segs,rejects=map(int,match.groups())
                        r["tun"]={"frames":frames,"groups":groups,"segments":segs,"rejected":rejects}
                        assert groups and segs>groups, "no segmentation witnessed"
                    else:
                        assert not match and "WBD_P1_TUN_RX_GSO enabled=1" not in log
                assert r["udp_rx"]["received"]>0 and r["udp_rx"]["sample_oneway_p99_ms"] is not None
                summary={k:r[k] for k in ("source","arm","tcp_window_mbps","udp_window_mbps","udp_missing",
                     "tcp_zero_seconds","max_full_gap_s","endpoint_cpu_s_per_gib","host_cpu_s_per_gib","tcp_exact")}
                summary.update(udp_p99_ms=r["udp_rx"]["sample_oneway_p99_ms"],tun=r.get("tun"))
                if loss:
                    assert r["ge_from_business_syn"]
                    summary["app_sndbuf"]=r["tcp_tx"]["socket_sndbuf"]
                    assert 0 < summary["app_sndbuf"] <= 262144
                ticks={k:r["memory_after"][k]["ticks"]-r["memory_before"][k]["ticks"] for k in ("server","client")}
                for k in ticks:
                    summary[k+"_cpu_s_per_gib"]=summary["endpoint_cpu_s_per_gib"]*ticks[k]/sum(ticks.values())
                summary.update(trial=trial, direction=mixed.DIRECTION, mode=mixed.MODE, witness=witness, ge=loss, drops_pct=rates, middle_last=info)
                print("P1_TRIAL",json.dumps(summary),flush=True)
                rows.append(summary)
                h.save(h.O/"p1.json",rows)
            assert sorted(r["arm"] for r in rows)==["A","B"]
            candidate=next(x for x in rows if x["arm"]=="B")
            w=candidate["witness"]
            if "relay" in enabled:
                assert w["client"]["local_runs" if mixed.DIRECTION=="up" else "middle_runs"]>0, w
            if "socket" in enabled:
                assert w["server"]["bytes"]>0, w
            if "buffer" in enabled:
                assert w["client"]["hit"]==1, w
                if mixed.DIRECTION=="down": assert w["server"]["hit"]==1, w
    finally:
        for n in reversed(h.N):
            subprocess.run(["ip","netns","del",n],check=False)

if __name__=="__main__":
    main()
