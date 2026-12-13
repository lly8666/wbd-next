"""H2837: frozen product capacity attribution, no production changes.
Apply after H2827/H2829(score)/H2832/H2834/H2836.
"""
import ast,pathlib
p=pathlib.Path("tools/m0_dual_tcp_symmetric_matrix.py")
s=p.read_text()
def rw(a,b):
    global s
    assert s.count(a)==1,(a[:120],s.count(a))
    s=s.replace(a,b)
# The child UDP processes read these fixture-only variables; account uses the
# same per-arm size in the parent. No change to business product or wire.
u=pathlib.Path("tools/m0_udp_up_capacity.py")
t=u.read_text()
assert t.count("SIZE=1200\n")==1
t=t.replace("SIZE=1200\n",'SIZE=int(os.environ.get("H2837_UDP_SIZE","1200"))\n')
ast.parse(t);u.write_text(t)
rw('        for i,arm in enumerate(order):\n            if native_direction:',
   '''        capacity_kind=os.environ["H2837_CAPACITY"]
        assert capacity_kind in ("rps","equal-bits","equal-pps")
        assert final_workload in ("udp","mixed") and loss==5 and candidate_mode=="fixed"
        if capacity_kind!="rps":assert final_workload=="udp"
        def router_rps(mask=None):
            # Namespace-local veth only; no global kernel setting.
            return h.ns(h.R,"sh","-c",\'for p in /sys/class/net/rc0/queues/rx-*/rps_cpus /sys/class/net/rs0/queues/rx-*/rps_cpus; do test -f "$p" || exit 2; if [ "$1" != read ]; then printf "%s\\\\n" "$1" > "$p" || exit 3; fi; printf "%s %s\\\\n" "$p" "$(cat "$p")"; done\',"rps", "read" if mask is None else mask)
        def host_network_work():
            return {k:pathlib.Path(k).read_text() for k in ("/proc/softirqs","/proc/net/softnet_stat")}
        capacity_plan={
            "rps":{"B":(1200,400),"C":(1200,400)},
            "equal-bits":{"B":(1200,200),"C":(600,200)},
            "equal-pps":{"B":(1200,400),"C":(600,200)},
        }[capacity_kind]
        for i,arm in enumerate(order):
            import m0_udp_up_capacity as udp_fixture
            UDP_SIZE,capacity_rate=capacity_plan[arm]
            UDP_RATE=capacity_rate*1000000
            udp_fixture.SIZE=UDP_SIZE
            udp_fixture.RATE=UDP_RATE
            udp_fixture.COUNT=UDP_RATE*UDP_SECONDS//(8*UDP_SIZE)
            if capacity_kind=="rps":
                cpus=sorted(os.sched_getaffinity(0))
                assert cpus and max(cpus)<32
                target=sum(1<<c for c in cpus) if arm=="C" else 0
                rps_before=router_rps(format(target,"x"))
                assert rps_before.strip() and all(int(x.split()[-1].replace(",",""),16)==target for x in rps_before.splitlines()),rps_before
            if native_direction:''')
rw('            row["fec_trace"]=trace and arm=="C"',
   '''            row["fec_trace"]=trace and arm=="C"
            row["capacity_trial"]=capacity_kind
            row["udp_payload_size"]=UDP_SIZE
            row["udp_offer_target_pps"]=UDP_RATE/(8*UDP_SIZE)
            if capacity_kind=="rps":row["router_rps_before"]=rps_before''')
rw('                row["split_trial"]=int(arm=="C")','                row["split_trial"]=int(final_workload=="mixed")')
rw('                        udp_env=[*load_env,"WBD_UDP_SAMPLE_LATENCY=1"]',
   '                        udp_env=[*load_env,"WBD_UDP_SAMPLE_LATENCY=1","H2837_UDP_SIZE="+str(UDP_SIZE),"WBD_UDP_RATE_MBPS="+str(UDP_RATE//1000000)]')
rw('                row["runner_stat_before"]=pathlib.Path("/proc/stat").read_text().splitlines()[0]',
   '''                row["host_network_before"]=host_network_work()
                row["runner_stat_before"]=pathlib.Path("/proc/stat").read_text().splitlines()[0]''')
rw('                row["runner_stat_after"]=pathlib.Path("/proc/stat").read_text().splitlines()[0]',
   '''                row["host_network_after"]=host_network_work()
                if capacity_kind=="rps":
                    row["router_rps_after"]=router_rps()
                    assert row["router_rps_after"]==row["router_rps_before"]
                row["runner_stat_after"]=pathlib.Path("/proc/stat").read_text().splitlines()[0]''')
# This check is on the composed fixture, not a product change: the outer
# experiment selection must not be re-bound by any earlier patch.
tree=ast.parse(s)
for name in ("capacity_kind","capacity_plan"):
    stores=[x.lineno for x in ast.walk(tree) if isinstance(x,ast.Name) and x.id==name and isinstance(x.ctx,ast.Store)]
    assert len(stores)==1,(name,stores)
p.write_text(s)
print("WBD_H2839_CAPACITY_FIXTURE")
