import ast,pathlib
p=pathlib.Path("tools/m0_dual_tcp_symmetric_matrix.py")
s=p.read_text()
def rw(a,b):
    global s
    assert s.count(a)==1,(a[:100],s.count(a))
    s=s.replace(a,b)
rw("                if final_workload:\n                    row[\"load_start_unix\"]=time.time()","                if final_workload:\n                    capture=[]\n                    if os.environ.get(\"H2830_CAPTURE\")==\"1\":\n                        for side,space,dev in ((\"tx\",h.R,\"rc0\"),(\"rx\",h.S,\"wan0\")):\n                            capture.append(h.spawn(space,d/(\"h2830-\"+side+\".log\"),\"sh\",\"-c\",'sleep 8; exec timeout -s INT 10 \"$@\"',\"capture\",\"tcpdump\",\"-n\",\"-Q\",\"in\",\"-B\",\"16384\",\"-s\",\"96\",\"-i\",dev,\"-w\",str(d/(\"h2830-\"+side+\".pcap\")),\"tcp and src host 10.248.81.2 and dst host 10.248.82.2 and dst port 443\"))\n                    row[\"load_start_unix\"]=time.time()")
rw("                if origin:origin.wait(timeout=20)","                if origin:origin.wait(timeout=20)\n                if os.environ.get(\"H2830_CAPTURE\")==\"1\":\n                    for proc in capture:proc.wait(timeout=10)\n                    from m0_h2830_outer_arrival import ledger\n                    row[\"outer_arrival_ledger\"]=ledger(d)")
rw("                env=[\"WBD_M0_ACK_PROBE=2\",\"WBD_M0_ACK_PROBE_PORT=5402\",\"WBD_M0_RX_PACKET_STATS=1\",\"LD_LIBRARY_PATH=\"+str(root)]","                env=[\"WBD_M0_ACK_PROBE=2\",\"WBD_M0_ACK_PROBE_PORT=5402\",\"WBD_M0_RX_PACKET_STATS=1\",\"LD_LIBRARY_PATH=\"+str(root)]\n                if os.environ.get(\"H2830_RECOVERY\")==\"1\":\n                    row[\"recovery_probe\"]=\"1\" if arm==\"C\" else \"0\"\n                    env.append(\"WBD_M0_MIDDLE_RECOVERY_PROBE=\"+row[\"recovery_probe\"])")
rw("                        assert middle\n                        expected_sack=True","                        assert middle\n                        if os.environ.get(\"H2830_RECOVERY\")==\"1\":\n                            probes=[x for x in log.splitlines() if \"WBD_M0_RECOVERY_PROBE leg=\"+role+\"-middle \" in x]\n                            row.setdefault(\"recovery_receipts\",{})[role]=probes\n                            assert bool(probes)==(arm==\"C\"),(role,arm,probes)\n                        expected_sack=True")
ast.parse(s)
p.write_text(s)
