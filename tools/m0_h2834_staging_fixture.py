"""Same probe binary, explicit existing-turn lab variants, truthful mixed metrics."""
import ast,pathlib
p=pathlib.Path("tools/m0_dual_tcp_symmetric_matrix.py")
s=p.read_text()
def rw(a,b):
    global s
    assert s.count(a)==1,(a[:100],s.count(a))
    s=s.replace(a,b)
rw('                env=["WBD_M0_ACK_PROBE=2","WBD_M0_ACK_PROBE_PORT=5402","WBD_M0_RX_PACKET_STATS=1","LD_LIBRARY_PATH="+str(root)]','''                env=["WBD_M0_ACK_PROBE=2","WBD_M0_ACK_PROBE_PORT=5402","WBD_M0_RX_PACKET_STATS=1","LD_LIBRARY_PATH="+str(root)]
                row["staging_trial"]="baseline" if arm=="B" else os.environ["H2834_TRIAL"]
                env.append("WBD_M0_H2834_STAGING_TURN="+row["staging_trial"])''')
rw('                    assert "WBD_DUAL_RUST_TCP_OWNER_STOP" in log and "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log','''                    assert "WBD_DUAL_RUST_TCP_OWNER_STOP" in log and "V4_PUBLIC_SHARED_TUN_STOP" in log and "reader_joined=1" in log
                    trial=row["staging_trial"]
                    marker="WBD_M0_H2834_TURN ready4="+str(int(trial in ("ready4","both")))+" cap_exit_service="+str(int(trial in ("service","both")))
                    assert marker in log,(role,marker)
                    row.setdefault("staging_receipts",{})[role]=[line for line in log.splitlines() if line.startswith(("WBD_M0_H2834_TURN ","WBD_M0_TCP_PUBLISH ","WBD_M0_TCP_OWNER ","WBD_M0_TCP_INGRESS_SERVICE_STOP ","WBD_M0_TCP_M4_CLOCK "))]''')
rw('                row["status"]="MEASURED_UDP_ACCOUNTED" if udp_only else "MEASURED_EXACT"','''                if final_workload=="mixed":
                    rx=row["origin"] if direction=="up" else row["client"]
                    tcp_bytes=rx["received"]
                    udp_bytes=row["udp_up"]["received"]*UDP_SIZE
                    row["mixed_accounted"]={"tcp_steady_mbps":row["business_mbps"],
                        "tcp_window_mbps":sum(rx["rx_bytes_per_second"])*8/seconds/1e6,
                        "tcp_zero_seconds":sum(v==0 for v in rx["rx_bytes_per_second"]),
                        "tcp_tail_bytes":rx["rx_after_business_bytes"],
                        "udp_delivered_mbps":row["udp_up"]["delivered_mbps"],
                        "udp_missing":row["udp_up"]["missing"],
                        "total_delivered_bytes_including_tail":tcp_bytes+udp_bytes,
                        "endpoint_cpu_s_per_total_delivered_gib":sum(row["product_cpu_s"].values())/((tcp_bytes+udp_bytes)/2**30)}
                row["status"]="MEASURED_UDP_ACCOUNTED" if udp_only else "MEASURED_EXACT"''')
ast.parse(s)
p.write_text(s)
