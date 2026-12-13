"""H2824: isolate forward jitter with both arms using the H2823 improved test topology."""
import ast
import pathlib
w=pathlib.Path("tools/m0_w2_direct_batch.py")
s=w.read_text(encoding="utf-8")
def rw(a,b):
    global s
    assert s.count(a)==1,("H2824_ANCHOR",a[:120],s.count(a))
    s=s.replace(a,b)
rw('shape_action="shape-ge0-data"','shape_action="shape-ge0" if arm=="B" else "shape-ge0-data"')
rw('jitter=(dev=="l4router0")','jitter=(dev=="l4router0" and row["arm"]=="C")')
rw('"kind":"guest_server_owner_cpu_isolation"','"kind":"isolated_topology_fixed_delay_vs_forward_jitter"')
rw('expected=sorted(set(rt["available_cpus"])-{rt["eth_cpu"],rt["wan_cpu"]}) if arm=="C" else rt["available_cpus"]','expected=sorted(set(rt["available_cpus"])-{rt["eth_cpu"],rt["wan_cpu"]})')
rw('            d=out/("case-"+str(i));d.mkdir();row={"arm":arm,"scene":SCENE,"mode":MODE,"status":"INCOMPLETE","rotation_required":rotations[i],"dns_required":not(FOLLOW and MODE in ("fixed","game2off","auto","game4off","game4fixed"))}',
'''            d=out/("case-"+str(i));d.mkdir();row={"arm":arm,"scene":SCENE,"mode":MODE,"status":"INCOMPLETE","rotation_required":rotations[i],"dns_required":not(FOLLOW and MODE in ("fixed","game2off","auto","game4off","game4fixed"))}
            from m0_h2824_cpu_calibrate import measure as cpu_calibrate
            # No product active: sequential host/guest calibration, not concurrent load.
            row["runner_calibration"]={"windows":cpu_calibrate(),"wsl":json.loads(h.wsl("python3",h.wpath(root/"tools/m0_h2824_cpu_calibrate.py")))}''')
rw('                    safe["path_census"]=row.get("path_census")','                    safe["runner_calibration"]=row.get("runner_calibration")\n                    safe["path_census"]=row.get("path_census")')
ast.parse(s);w.write_bytes(s.encode("utf-8"))
w=pathlib.Path("tools/m0_winxdp_pressure_server.py")
s=w.read_text(encoding="utf-8")
rw('if key=="server" and CASES[current].get("server_variant")=="candidate":','if key=="server":')
ast.parse(s);w.write_bytes(s.encode("utf-8"))
print("WBD_H2824_CALIBRATED_JITTER_FIXTURE")
