"""H2823: isolate server product execution from guest network CPUs.
Both arms use identical split RPS and 8192 backlog; no product changes.
"""
import ast
import pathlib
w=pathlib.Path("tools/m0_w2_direct_batch.py")
s=w.read_text(encoding="utf-8")
def rw(a,b):
    global s
    assert s.count(a)==1,("H2823_ANCHOR",a[:120],s.count(a))
    s=s.replace(a,b)
rw('path_count("rps-split" if arm=="C" else "rps-same")','path_count("rps-split")')
rw('"kind":"guest_rps_same_vs_split_cpu"','"kind":"guest_server_owner_cpu_isolation"')
rw('assert (rt["eth_cpu"]!=rt["wan_cpu"])==(arm=="C"),rt','assert rt["eth_cpu"]!=rt["wan_cpu"],rt')
rw('                        del rt["restore_token"]','''                        del rt["restore_token"]
                        expected=sorted(set(rt["available_cpus"])-{rt["eth_cpu"],rt["wan_cpu"]}) if arm=="C" else rt["available_cpus"]
                        assert len(expected)>=2
                        safe["server_execution"]={k:row[k]["execution"] for k in ("server_cpu_before","server_cpu_after")}
                        for v in safe["server_execution"].values():
                            assert v["process_affinity"]==expected and v["threads"],v
                        safe["server_execution_expected"]=expected''')
ast.parse(s);w.write_bytes(s.encode("utf-8"))
w=pathlib.Path("tools/m0_winxdp_pressure_server.py")
s=w.read_text(encoding="utf-8")
rw('    p=subprocess.Popen([*prefix,*map(str,args)],cwd=TMP if NATIVE else ROOT,stdout=f,stderr=subprocess.STDOUT,start_new_session=True);procs[key]=p;return p',
'''    if key=="server" and CASES[current].get("server_variant")=="candidate":
        cpus=sorted(os.sched_getaffinity(0))
        assert len(cpus)>=4
        network={cpus[0],cpus[len(cpus)//2]}
        remaining=sorted(set(cpus)-network)
        prefix.extend(["taskset","-c",",".join(map(str,remaining))])
    p=subprocess.Popen([*prefix,*map(str,args)],cwd=TMP if NATIVE else ROOT,stdout=f,stderr=subprocess.STDOUT,start_new_session=True);procs[key]=p;return p''')
rw('    return {"pid":pid,"exe":exe,"start_ticks":int(fields[19]),"cpu_ticks":int(fields[11])+int(fields[12]),"hz":os.sysconf("SC_CLK_TCK"),"monotonic_ns":time.monotonic_ns()}',
'''    execution={"process_affinity":sorted(os.sched_getaffinity(pid)),"threads":[]}
    for task in pathlib.Path("/proc/"+str(pid)+"/task").iterdir():
        try:
            text=(task/"stat").read_text()
            name=text.split("(",1)[1].rsplit(")",1)[0]
            f=text.rsplit(")",1)[1].split()
            execution["threads"].append({"tid":int(task.name),"name":name,"start_ticks":int(f[19]),"cpu_ticks":int(f[11])+int(f[12]),"last_cpu":int(f[36]),"affinity":sorted(os.sched_getaffinity(int(task.name)))})
        except (FileNotFoundError,ProcessLookupError):
            continue
    return {"pid":pid,"exe":exe,"start_ticks":int(fields[19]),"cpu_ticks":int(fields[11])+int(fields[12]),"hz":os.sysconf("SC_CLK_TCK"),"monotonic_ns":time.monotonic_ns(),"execution":execution}''')
ast.parse(s);w.write_bytes(s.encode("utf-8"))
print("WBD_H2823_SERVER_OWNER_CPU_FIXTURE seconds=90 backlog=8192 split_rps_both")
