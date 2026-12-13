"""H2821: 90s diagnostic-only, same forward jitter, guest backlog causal intervention."""
import ast
import pathlib
w=pathlib.Path("tools/m0_w2_direct_batch.py")
t=pathlib.Path("tools/m0_winxdp_pressure_tcp.py")
s=w.read_text(encoding="utf-8")
def rw(a,b):
    global s
    assert s.count(a)==1,("H2821_ANCHOR",a[:120],s.count(a))
    s=s.replace(a,b)
# Both Windows and Linux run the same generated fixture file.
rw('300 if ROUTED_NORMAL_TCP300 else int(os.environ.get("WBD_W3_STRESS_SECONDS","360"))','90 if ROUTED_NORMAL_TCP300 else int(os.environ.get("WBD_W3_STRESS_SECONDS","360"))')
rw('SECONDS==(CALIBRATION_SECONDS if SHORT_GE0 else 300)','SECONDS==(CALIBRATION_SECONDS if SHORT_GE0 else 90)')
rw('assert SECONDS==300 and ROUTED_NORMAL_TCP300 and ROUTED_L4','assert SECONDS==90 and ROUTED_NORMAL_TCP300 and ROUTED_L4')
rw('tx["window_seconds"]==rx["window_seconds"]==300','tx["window_seconds"]==rx["window_seconds"]==SECONDS')
rw('tx["tx_shutdown_elapsed_s"]>=299.99','tx["tx_shutdown_elapsed_s"]>=SECONDS-.01')
rw('len(rx["rx_bytes_per_second"])==300','len(rx["rx_bytes_per_second"])==SECONDS')
rw('start=rx["window_start_unix"];end=start+300','start=rx["window_start_unix"];end=start+SECONDS')
rw('"window_seconds_each":300,"drain_budget_s":120','"window_seconds_each":SECONDS,"drain_budget_s":120')
rw('8*sum(bins)/300/1e6,"steady_goodput_mbps":8*sum(bins[10:295])/285/1e6','8*sum(bins)/SECONDS/1e6,"steady_goodput_mbps":8*sum(bins[10:SECONDS-5])/(SECONDS-15)/1e6')
s=s.replace('*8/300/1e6','*8/SECONDS/1e6')
# Same direction on both arms; vary only guest kernel backlog, not rate or product.
rw('shape_action="shape-ge0-data" if arm=="B" else "shape-ge0-ack"','shape_action="shape-ge0-data"')
rw('jitter=(dev==("l4router0" if row["arm"]=="B" else "eth0"))','jitter=(dev=="l4router0")')
rw('                    row["path_census"]["open"]=path_count("open")','''                    row["path_census"]["open"]=path_count("open")
                    old_backlog=row["path_census"]["open"]["backlog_limit"]
                    requested_backlog=8192 if arm=="C" else old_backlog
                    assert 0<old_backlog<8192,old_backlog
                    row["path_census"]["backlog_trial"]={"original":old_backlog,"requested":requested_backlog}
                    row["path_census"]["backlog_trial"]["readback"]=path_count("backlog-"+str(requested_backlog))["actual"]''')
rw('                        try:row["path_census"]["closed"]=path_count("close")','''                        if "backlog_trial" in row["path_census"]:
                            try:row["path_census"]["backlog_trial"]["restored"]=path_count("backlog-"+str(row["path_census"]["backlog_trial"]["original"]))["actual"]
                            except Exception as exc:row["path_census"]["backlog_restore_error"]=type(exc).__name__
                        try:row["path_census"]["closed"]=path_count("close")''')
rw('                    safe["path_census"]=row.get("path_census")','''                    safe["diagnostic_scope"]={"seconds":SECONDS,"kind":"guest_netdev_max_backlog","arm":arm,"qualification":"short diagnostic, not long-tail acceptance"}
                    safe["path_census"]=row.get("path_census")
                    if safe["verified"]:
                        tr=safe["path_census"]["backlog_trial"]
                        assert tr["requested"]==tr["readback"] and tr["restored"]==tr["original"],tr
                        assert all(safe["path_census"][k]["backlog_limit"]==tr["requested"] for k in ("before_business","after_business","after_peer_drain","after_both_stop")),tr
                        assert safe["measurement"]["window_seconds_each"]==SECONDS==90''')
ast.parse(s);w.write_bytes(s.encode("utf-8"))
s=t.read_text(encoding="utf-8")
assert s.count("seconds!=300")==2
s=s.replace("seconds!=300","seconds not in (90,300)")
ast.parse(s);t.write_bytes(s.encode("utf-8"))
print("WBD_H2821_SHORT_BACKLOG_FIXTURE seconds=90")
