"""Read only previously produced exact-source qualification artifacts."""
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import sys
from zipfile import ZipFile

SOURCE = "ea3ec716a3e4d1fa88220af363a9ae5468a71359"
ARTIFACTS = {
    "fixed": (17232261451, "7d9ea23783bc4ab18d1fb46057a6eff1e89786b57ea46dda4d99384dec76c32a"),
    "game2-fec": (17230763458, "b66648f15bf1aec84569501f66f3147ddea1340fd25bf0bdf91dd598dd276d46"),
    "game4-fec": (17231918256, "337ecc0488812133c951f00cedb8e8524dc57ec250a8d9a7b3cce608532d518a"),
}

def member(z, name):
    roots = [p for p in z.namelist() if PurePosixPath(p).name == name and "mode-results/" not in p]
    assert len(roots) == 1, (name, roots)
    return z.read(roots[0]).decode("utf-8-sig", errors="replace")

def verify(directory):
    summary = {}
    for mode, (artifact, digest) in ARTIFACTS.items():
        p = directory / (str(artifact)+".zip")
        assert hashlib.sha256(p.read_bytes()).hexdigest() == digest
        with ZipFile(p) as z:
            assert z.testzip() is None
            r = json.loads(member(z, mode+"-report.json"))
            log = member(z, "client.log")
            assert r["product_binary_source"] == r["linux_binary_source"] == SOURCE
            assert r["mode_public"] == "PASS_ACTUAL_WINDOWS_LINUX_NATIVE_"+mode
            assert r["app_duplex"] == "PASS_ACTUAL_TWO_OS_KERNEL_UDP"
            assert r["tcp_duplex"] == "PASS_REAL_WINDOWS_TO_LINUX_NATIVE_ORIGIN_TCP"
            assert r["stop"] == "PASS_BOTH_OWNED"
            if mode == "fixed":
                assert "WBD_H3067_LOCAL_MSS_POLICY aligned=true carrier=windows-fixed" in log
                assert "WBD_H3066_FIXED_IDLE_POLICY early=true" in log
                rows = json.loads(member(z, "h3058-browser-upload.json"))
                up = [a for a in rows if a["profile"] == "ge20" and a["business_direction"] == "up"]
                assert len(up) == 2 and all("Edg/" in a["user_agent"] for a in up)
                fields = ("serial","parallel4","browser_bulk","sustained4","adaptive4","python_bulk")
                assert all(a[k]["hashes"] == "PASS" for a in up for k in fields)
                assert all(a["impairment"]["nominal_added_rtt_ms"] == 400 and a["impairment"]["restored"] for a in up)
                summary[mode] = {"artifact": artifact, "earlier_fec": True, "mss_aligned": True,
                                 "sustained_fixed_mbps": [a["sustained4"]["upload_mbps"] for a in up],
                                 "adaptive_mbps": [a["adaptive4"]["upload_mbps"] for a in up],
                                 "hashes": "PASS", "stop": r["stop"]}
                continue
            game = mode.removesuffix("-fec")
            lanes = int(game[4:])
            assert "WBD_H3067_LOCAL_MSS_POLICY aligned=true carrier=windows-game" in log
            fec = re.search(rf"WBD_GAME_FEC_PIPELINE_STOP depth=\d+ lanes={lanes} peak_flights=\d+ source_offered=\d+ repair_copied=([1-9]\d*)", log)
            server = member(z, "server.log")
            l4 = re.search(r"WBD_M0_ARCH_L4_STOP published=([1-9]\d*) completed=(\d+) full=\d+ kicks=\d+ pending=0\b",server)
            assert fec and l4 and l4[1] == l4[2]
            assert re.search(rf"WBD_CLIENT_QOS_APPLIED server=true .* carrier={game} backend=l4\b", server)
            assert r[game+"_router_cleanup"] == "OWNED_REMOVED"
            b = r[game+"_native_up"]
            assert b["status"] == "MEASURED_EXACT" and b["rx_mbps"] > 0
            assert b["fixture_injected_delay_ms"] == 400 and b["fixture_injected_loss_pct"] == 20
            g = b["routed_ge20"]
            assert g["status"] == ("BOTH_EGRESSES_BOTH_LANES_MEASURED" if lanes==2 else "BOTH_EGRESSES_FOUR_LANES_MEASURED")
            rx, tx = b["linux"]["bulk"], b["windows"]["bulk"]
            assert rx["window_seconds"] == tx["window_seconds"] == 30
            assert tx["sent"] == rx["received"] > 0 and tx["tx_sha256"] == rx["rx_sha256"]
            assert rx["rx_end"] == tx["rx_end"] == "eof" and not (rx["errors"] or tx["errors"])
            summary[mode] = {"artifact": artifact, "mss_aligned": True, "rx_mbps": b["rx_mbps"],
                            "steady_window_seconds": b["steady_window_seconds"],"rx_bytes": rx["received"],
                            "receipt_sha256": rx["rx_sha256"], "max_receiver_gap_s":rx["max_rx_gap_s"], "parity_driver_copied":int(fec[1]),
                            "linux_l4_published_completed":int(l4[1]),"stop":r["stop"]}
    return {"status":"PASS_ARCHIVED_REAL_BUSINESS_RECEIPTS", "product_source":SOURCE, "modes":summary,
            "physical": "NOT_RUN", "new_network_run": False}

if __name__ == "__main__":
    print(json.dumps(verify(Path(sys.argv[1])), indent=2))
