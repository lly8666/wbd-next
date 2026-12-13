"""H2822: isolate guest receive execution CPUs, equal backlog and same product."""
import ast
import pathlib
w=pathlib.Path("tools/m0_w2_direct_batch.py")
s=w.read_text(encoding="utf-8")
def rw(a,b):
    global s
    assert s.count(a)==1,("H2822_ANCHOR",a[:120],s.count(a))
    s=s.replace(a,b)
rw('requested_backlog=8192 if arm=="C" else old_backlog','requested_backlog=8192')
rw('                    row["path_census"]["backlog_trial"]["readback"]=path_count("backlog-"+str(requested_backlog))["actual"]',
'''                    row["path_census"]["backlog_trial"]["readback"]=path_count("backlog-"+str(requested_backlog))["actual"]
                    row["path_census"]["rps_trial"]=path_count("rps-split" if arm=="C" else "rps-same")''')
rw('                        row["path_census"]["before_business"]=path_count("snap")',
'''                        row["path_census"]["before_business"]=path_count("snap")
                        row["path_census"]["rps_before_business"]=path_count("rps-read")''')
rw('                        if "backlog_trial" in row["path_census"]:',
'''                        if "rps_trial" in row["path_census"]:
                            rt=row["path_census"]["rps_trial"]
                            try:
                                rt["before_restore"]=path_count("rps-read")
                                rt["restored"]=path_count("rps-restore-"+rt["restore_token"])
                            except Exception as exc:row["path_census"]["rps_restore_error"]=type(exc).__name__
                        if "backlog_trial" in row["path_census"]:''')
rw('"kind":"guest_netdev_max_backlog"','"kind":"guest_rps_same_vs_split_cpu"')
rw('                        assert safe["measurement"]["window_seconds_each"]==SECONDS==90',
'''                        assert safe["measurement"]["window_seconds_each"]==SECONDS==90
                        rt=safe["path_census"]["rps_trial"]
                        assert (rt["eth_cpu"]!=rt["wan_cpu"])==(arm=="C"),rt
                        assert rt["readback"]==safe["path_census"]["rps_before_business"]==rt["before_restore"],rt
                        assert rt["restored"]==rt["original"],rt
                        del rt["restore_token"]''')
ast.parse(s);w.write_bytes(s.encode("utf-8"))
print("WBD_H2822_RPS_FIXTURE seconds=90 backlog=8192")
