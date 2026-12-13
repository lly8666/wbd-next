"""H2836 one same-binary split admission/ready work candidate.
Apply after H2827, H2829(score), H2832, H2834. Both H2834 staging flags OFF.
"""
import ast,os,pathlib
p=pathlib.Path("tools/m0_dual_tcp_symmetric_matrix.py")
s=p.read_text()
def rw(a,b):
    global s
    assert s.count(a)==1,(a[:120],s.count(a))
    s=s.replace(a,b)
rw('                env.append("WBD_M0_H2834_STAGING_TURN="+row["staging_trial"])',
   '''                env.append("WBD_M0_H2834_STAGING_TURN="+row["staging_trial"])
                row["split_trial"]=int(arm=="C")
                env.append("WBD_M0_H2836_SPLIT="+str(row["split_trial"]))''')
rw('                    assert marker in log,(role,marker)',
   '''                    assert marker in log,(role,marker)
                    active=row["split_trial"]
                    split="WBD_M0_H2836_SPLIT active="+str(active)+" local_slots="+str(512 if active else 1024)+" middle_slots="+str(512 if active else 0)
                    assert split in log,(role,split)
                    stops=[x for x in log.splitlines() if x.startswith("WBD_M0_H2836_SPLIT_STOP ")]
                    if active:
                        assert stops,(role,split)
                    row.setdefault("split_receipts",{})[role]={"active":active,"stop":stops}''')
for phase in ("before","after"):
    rw(f'                if downlink_capacity or native_direction or arch_trial in ("l3","l4","l5","l6","l7"):row["thread_cpu_{phase}"]={{r:thread_cpu(p) for r,p in (("client",client),("server",server))}}',
       f'                if final_workload:row["thread_cpu_{phase}"]={{r:thread_cpu(p, runnable=True) for r,p in (("client",client),("server",server))}}')
if os.environ.get("H2836_COUNTER")=="1":
    rw('                if final_workload:\n                    # The UDP download registration runs before impairment; data still waits at load-go.',
       '''                if final_workload:
                    assert final_workload=="mixed" and loss==5 and not timed_udp_fixture
                    udp_direction="down" if direction=="up" else "up"
                    row["udp_direction"]=udp_direction
                    # The UDP download registration runs before impairment; data still waits at load-go.''')
    rw('udp_origin=h.spawn(h.T,d/"udp-origin.log",*udp_env,sys.executable,udp_tool,"receiver" if direction=="up" else "download-origin",HOST)',
       'udp_origin=h.spawn(h.T,d/"udp-origin.log",*udp_env,sys.executable,udp_tool,"receiver" if udp_direction=="up" else "download-origin",HOST)')
    rw('udp_app=h.spawn(h.C,d/"udp-app.log",*udp_env,sys.executable,udp_tool,"sender" if direction=="up" else "download-client",HOST,"0.0.0.0")\n                        udp_sender,udp_receiver=(udp_app,udp_origin) if direction=="up" else (udp_origin,udp_app)',
       'udp_app=h.spawn(h.C,d/"udp-app.log",*udp_env,sys.executable,udp_tool,"sender" if udp_direction=="up" else "download-client",HOST,"0.0.0.0")\n                        udp_sender,udp_receiver=(udp_app,udp_origin) if udp_direction=="up" else (udp_origin,udp_app)')
    rw('                    if direction=="down":assert tuple(b["peer"])==tuple(a["local"])\n                    if timed_udp_fixture:',
       '                    if udp_direction=="down":assert tuple(b["peer"])==tuple(a["local"])\n                    if timed_udp_fixture:')
ast.parse(s)
p.write_text(s)
print("WBD_H2836_SPLIT_FIXTURE")
