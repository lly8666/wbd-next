"""Same binary, same runner, Normal upload with sparse UDP competing for the TUN."""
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
    assert mixed.MODE == "normal" and mixed.DIRECTION == "up"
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
                r=mixed.arm(index,arm,0,d,tun_gso=arm=="B")
                case=h.O/f"{index:02}-{arm}-ge0"
                assert r["status"]=="MEASURED" and r["tcp_exact"] and r["tcp_tx"]["sent"]>0, r.get("error")
                assert not any(r["app_exit_codes"]) and not r.get("stop_errors")
                for role in ("server","client"):
                    log=(case/f"{role}.log").read_text(errors="replace")
                    assert "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log
                    match=re.search(r"WBD_P1_TUN_RX_STOP frames=(\d+) aggregates=(\d+) segments=(\d+) rejected=(\d+)",log)
                    if role=="client" and arm=="B":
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
                print("P1_RESULT",json.dumps(summary),flush=True)
                rows.append(summary)
                h.save(h.O/"p1.json",rows)
            assert sorted(r["arm"] for r in rows)==["A","B"]
    finally:
        for n in reversed(h.N):
            subprocess.run(["ip","netns","del",n],check=False)

if __name__=="__main__":
    main()
