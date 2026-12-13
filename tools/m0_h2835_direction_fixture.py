"""H2835: fixed TCP direction; independently move identical UDP offered load.
Apply after H2827, H2829(score), H2832 and H2834 fixture patches.
No product change; both arms use baseline staging and the exact frozen bundle.
"""
import ast,pathlib
p=pathlib.Path("tools/m0_dual_tcp_symmetric_matrix.py")
s=p.read_text()
def rw(a,b):
    global s
    assert s.count(a)==1,(a[:120],s.count(a))
    s=s.replace(a,b)
rw('                row["staging_trial"]="baseline" if arm=="B" else os.environ["H2834_TRIAL"]',
   '                row["staging_trial"]="baseline"')
# Direction belongs to the UDP endpoint only; do not alter TCP, impairment or carrier.
rw('                if final_workload:\n                    # The UDP download registration runs before impairment; data still waits at load-go.',
   '''                if final_workload:
                    assert final_workload=="mixed" and loss==5 and not timed_udp_fixture
                    udp_direction=direction if arm=="B" else ("down" if direction=="up" else "up")
                    row["udp_direction"]=udp_direction
                    row["direction_trial"]="co" if arm=="B" else "counter"
                    # The UDP download registration runs before impairment; data still waits at load-go.''')
rw('udp_origin=h.spawn(h.T,d/"udp-origin.log",*udp_env,sys.executable,udp_tool,"receiver" if direction=="up" else "download-origin",HOST)',
   'udp_origin=h.spawn(h.T,d/"udp-origin.log",*udp_env,sys.executable,udp_tool,"receiver" if udp_direction=="up" else "download-origin",HOST)')
rw('udp_app=h.spawn(h.C,d/"udp-app.log",*udp_env,sys.executable,udp_tool,"sender" if direction=="up" else "download-client",HOST,"0.0.0.0")\n                        udp_sender,udp_receiver=(udp_app,udp_origin) if direction=="up" else (udp_origin,udp_app)',
   'udp_app=h.spawn(h.C,d/"udp-app.log",*udp_env,sys.executable,udp_tool,"sender" if udp_direction=="up" else "download-client",HOST,"0.0.0.0")\n                        udp_sender,udp_receiver=(udp_app,udp_origin) if udp_direction=="up" else (udp_origin,udp_app)')
rw('                    if direction=="down":assert tuple(b["peer"])==tuple(a["local"])\n                    if timed_udp_fixture:',
   '                    if udp_direction=="down":assert tuple(b["peer"])==tuple(a["local"])\n                    if timed_udp_fixture:')
for phase in ("before","after"):
    rw(f'                if downlink_capacity or native_direction or arch_trial in ("l3","l4","l5","l6","l7"):row["thread_cpu_{phase}"]={{r:thread_cpu(p) for r,p in (("client",client),("server",server))}}',
       f'                if final_workload:row["thread_cpu_{phase}"]={{r:thread_cpu(p, runnable=True) for r,p in (("client",client),("server",server))}}')
ast.parse(s)
p.write_text(s)
print("WBD_H2835_SYSTEM_DIRECTION_FIXTURE")
