"""H2828: external process sampling, no shipping-code changes. Run after H2827 native fixture."""
import ast,pathlib
p=pathlib.Path("tools/m0_dual_tcp_symmetric_matrix.py")
s=p.read_text()
def rw(a,b):
    global s
    assert s.count(a)==1,("H2828_ANCHOR",a[:120],s.count(a))
    s=s.replace(a,b)
rw("                if downlink_capacity or native_direction or arch_trial in (\"l3\",\"l4\",\"l5\",\"l6\",\"l7\"):row[\"thread_cpu_before\"]={r:thread_cpu(p) for r,p in ((\"client\",client),(\"server\",server))}","                if final_workload:row[\"thread_cpu_before\"]={r:thread_cpu(p, runnable=True) for r,p in ((\"client\",client),(\"server\",server))}")
rw("                    else:gate.touch()\n                    if game_tx_steady:","                    else:gate.touch()\n                    perf=os.environ.get(\"DUAL_MATRIX_PERF_BIN\",\"\")\n                    if perf:\n                        profile_log=(d/\"perf-record.log\").open(\"w\")\n                        profile_process=subprocess.Popen([\"sh\",\"-c\",'sleep 10; exec \"$@\"',\"profile\",perf,\"record\",\"-e\",\"cpu-clock\",\"-F\",\"99\",\"-p\",f\"{client.pid},{server.pid}\",\"-o\",str(d/\"perf.data\"),\"--\",\"sleep\",\"25\"],stdout=profile_log,stderr=subprocess.STDOUT)\n                        row[\"profile_pids\"]={\"client\":client.pid,\"server\":server.pid}\n                    if game_tx_steady:")
rw("                if downlink_capacity or native_direction or arch_trial in (\"l3\",\"l4\",\"l5\",\"l6\",\"l7\"):row[\"thread_cpu_after\"]={r:thread_cpu(p) for r,p in ((\"client\",client),(\"server\",server))}","                if final_workload:row[\"thread_cpu_after\"]={r:thread_cpu(p, runnable=True) for r,p in ((\"client\",client),(\"server\",server))}")
rw("                row[\"status\"]=\"MEASURED_UDP_ACCOUNTED\" if udp_only else \"MEASURED_EXACT\"","                row[\"feedback_receipts\"]={role:[line for line in (d/(role+\".log\")).read_text().splitlines() if any(k in line.upper() for k in (\"OUTER_REPAIR\",\"OUTER_RETRANS\",\"TCP_DETAIL\",\"TCP_INFO\",\"TCP_PUBLISH\",\"TCP_INGRESS_SERVICE\",\"TCP_SERVICE\",\"RAW_RX_PACKET_STATS\",\"FEC_MAX_PIPELINE_STOP\",\"FEC2_EGRESS_DIAG\"))][-80:] for role in (\"client\",\"server\")}\n                row[\"status\"]=\"MEASURED_UDP_ACCOUNTED\" if udp_only else \"MEASURED_EXACT\"")
ast.parse(s)
p.write_text(s)
print("WBD_H2828_PROFILE_FIXTURE")
