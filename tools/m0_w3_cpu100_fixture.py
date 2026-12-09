"""Private CI only: test-app CPU clocks and paired CPU/throughput receipts."""
import bisect
import json
import os
import pathlib
import sys
import time

def proc_cpu(pid):
    fields=(pathlib.Path("/proc")/str(pid)/"stat").read_text().rsplit(")",1)[1].split()
    return {"pid":pid,"start_ticks":int(fields[19]),"ticks":int(fields[11])+int(fields[12])}

def guest_cpu_sampler(identities):
    server,server_birth,app,app_birth=identities
    hz=os.sysconf("SC_CLK_TCK")
    def sample():
        begin=time.monotonic_ns()
        lines=pathlib.Path("/proc/stat").read_text().splitlines()
        times=list(map(int,lines[0].split()[1:9]))
        owner=proc_cpu(server)
        origin=proc_cpu(app)
        assert owner["start_ticks"]==server_birth and origin["start_ticks"]==app_birth
        end=time.monotonic_ns()
        return {"monotonic_ns":(begin+end)//2,"read_span_ns":end-begin,"hz":hz,
                "logical_cpus":sum(l.split()[0][3:].isdigit() for l in lines if l.startswith("cpu")),
                "total_ticks":sum(times),"busy_ticks":sum(times)-times[3]-times[4]-times[7],
                "iowait_ticks":times[4],"steal_ticks":times[7],"owner":owner,"app":origin}
    return sample

def windows_cpu_samples(proc,path,stop,host_reader):
    import ctypes
    from ctypes import wintypes
    kernel=ctypes.WinDLL("kernel32",use_last_error=True)
    proc_times=kernel.GetProcessTimes
    proc_times.argtypes=[wintypes.HANDLE]+[ctypes.POINTER(wintypes.FILETIME)]*4
    proc_times.restype=wintypes.BOOL
    handle=wintypes.HANDLE(int(proc._handle))
    def ticks(t):return (t.dwHighDateTime<<32)|t.dwLowDateTime
    with path.open("w",encoding="utf-8") as f:
        while not stop.is_set() and proc.poll() is None:
            start=time.monotonic_ns()
            host=host_reader()
            born,exited,km,usr=(wintypes.FILETIME() for _ in range(4))
            if not proc_times(handle,ctypes.byref(born),ctypes.byref(exited),ctypes.byref(km),ctypes.byref(usr)):
                raise ctypes.WinError(ctypes.get_last_error())
            app=time.process_time_ns()
            end=time.monotonic_ns()
            host.update(monotonic_ns=(start+end)//2,read_span_ns=end-start,
                        product_100ns=ticks(km)+ticks(usr),app_ns=app,
                        pid=proc.pid,created_100ns=ticks(born))
            print(json.dumps(host),file=f,flush=True)
            stop.wait(max(0,1-(end-start)/1e9))

def guest_clock_sample(control):
    lo=time.monotonic_ns()
    cpu=control("server","/cpu")
    hi=time.monotonic_ns()
    return cpu,[cpu["monotonic_ns"]-hi,cpu["monotonic_ns"]-lo]

def lines(path):
    return [json.loads(s) for s in path.read_text(encoding="utf-8").splitlines() if s.strip()]

def delta(rows,start,end,get):
    assert len(rows)>280,"missing active CPU observations"
    times=[r["monotonic_ns"] for r in rows]
    assert all(b>a for a,b in zip(times,times[1:])),"nonmonotonic CPU times"
    def interp(x):
        j=bisect.bisect_right(times,x)
        assert 0<j<len(rows),"CPU samples do not bracket business endpoint"
        a,b=rows[j-1],rows[j]
        span=b["monotonic_ns"]-a["monotonic_ns"]
        assert span<=2_500_000_000,"CPU boundary sample gap exceeds 2.5s"
        alpha=(x-a["monotonic_ns"])/span
        u,v=get(a),get(b)
        assert len(u)==len(v) and all(r>=l for l,r in zip(u,v)),"CPU counters went backward"
        return [l+alpha*(r-l) for l,r in zip(u,v)],[a["monotonic_ns"],b["monotonic_ns"]]
    before,left=interp(start)
    after,right=interp(end)
    result=[b-a for a,b in zip(before,after)]
    assert min(result)>=0
    return result,{"begin_bracket_ns":left,"end_bracket_ns":right,"samples":len(rows),
        "maximum_sampling_read_span_ns":max(r["read_span_ns"] for r in rows)}

def arm_receipt(row,out):
    try:
        return measured_arm(row,out)
    except (AssertionError,KeyError,ValueError,IndexError,OSError,ZeroDivisionError) as e:
        return {"status":"CPU_NOT_COMPARABLE","reason":str(e)[:180],
                "clock_offsets_guest_minus_windows_ns":row.get("cpu100_clock_offsets"),
                "ack_causality":"NOT_MEASURED","dpc":"NOT_MEASURED"}

def measured_arm(row,out):
    (a,b),(c,d)=row["cpu100_clock_offsets"]
    low=min(a,c);high=max(b,d)
    assert 0<=high-low<=750_000_000,"clock offset drift/bracket exceeds 0.75s"
    offset=(low+high)//2
    [win]=row["business"]["long"]["flows"]
    [guest]=row["server"]["peers"]
    tx,rx=(win,guest) if row["direction"]=="up" else (guest,win)
    assert tx["cpu100_app_pacer"]==rx["cpu100_app_pacer"]=="CUMULATIVE_PYTHON_64K"
    reference_ns=rx["clock_monotonic_ns"]
    windows_start=reference_ns-(offset if row["direction"]=="up" else 0)+10_000_000_000
    guest_start=windows_start+offset
    span_ns=285_000_000_000
    ws=lines(out/"cpu100-host-1hz.jsonl")
    gs=[x["cpu100_guest"] for x in lines(out/"routed-netem-1hz.jsonl")]
    [w_identity]=set((x["pid"],x["created_100ns"],x["logical_cpus"]) for x in ws)
    [g_identity]=set((x["owner"]["pid"],x["owner"]["start_ticks"],x["app"]["pid"],
                     x["app"]["start_ticks"],x["hz"],x["logical_cpus"]) for x in gs)
    hz=g_identity[4]
    wb=lambda x:(x["idle_100ns"],x["kernel_including_idle_100ns"],x["user_100ns"],x["product_100ns"],x["app_ns"])
    gb=lambda x:(x["total_ticks"],x["busy_ticks"],x["iowait_ticks"],x["steal_ticks"],x["owner"]["ticks"],x["app"]["ticks"])
    (idle,kernel,user,wproduct,wapp),we=delta(ws,windows_start,windows_start+span_ns,wb)
    (gt,gbusy,iowait,steal,gproduct,gapp),ge=delta(gs,guest_start,guest_start+span_ns,gb)
    seconds=span_ns/1e9
    wt=kernel+user
    host_busy=wt-idle
    assert 0<host_busy<=wt and 0<gbusy<=gt and min(wproduct,gproduct)>0,"nonpositive/invalid CPU workload"
    delivered=sum(rx["rx_bytes_per_second"][10:295])
    assert delivered==rx["steady_rx_bytes"] and delivered>0
    capacity=(w_identity[2],g_identity[5])
    assert min(capacity)>0 and abs(wt/1e7/(seconds*capacity[0])-1)<.15,"host aggregate core-capacity clock mismatch"
    assert abs(gt/hz/(seconds*capacity[1])-1)<.15,"WSL aggregate core-capacity clock mismatch"
    def product(s):
        return {"cpu_s":s,"core_equivalents":s/seconds,"cpu_s_per_delivered_gib":s/(delivered/2**30)}
    return {"status":"CPU_SAME_BUSINESS_WINDOW","interval_reception_elapsed_s":[10,295],
        "alignment":"receiver monotonic; paired local control RTT bounds the guest-minus-host offset; interpolate only bracketing cumulative endpoints",
        "clock_offsets_guest_minus_windows_ns":[[a,b],[c,d]],
        "cross_clock_uncertainty_bound_ns":high-low,"windows_start_ns":windows_start,"wsl_start_ns":guest_start,
        "requested_window_s":seconds,"windows_sample":we,"wsl_sample":ge,
        "delivered_bytes":delivered,"goodput_mbps":delivered*8/seconds/1e6,
        "sender_accepted_steady_mbps":tx["steady_accepted_bytes"]*8/seconds/1e6,
        "windows_process_identity":w_identity,"wsl_process_identity":g_identity,
        "host":{"busy_pct":100*host_busy/wt,"busy_core_equivalents":host_busy/1e7/seconds,
                "busy_cpu_s":host_busy/1e7,"total_cpu_s":wt/1e7,
                "logical_cpus":capacity[0],"includes_guest":True},
        "wsl_guest":{"busy_pct_excludes_iowait_steal":100*gbusy/gt,"busy_cpu_s":gbusy/hz,
               "total_cpu_s":gt/hz,"iowait_cpu_s":iowait/hz,"steal_cpu_s":steal/hz,"logical_cpus":capacity[1]},
        "windows_product":product(wproduct/1e7),"linux_product":product(gproduct/hz),
        "windows_fixture_app_process_cpu_s":wapp/1e9,"linux_fixture_app_process_cpu_s":gapp/hz,
        "ack_causality":"NOT_MEASURED","dpc":"NOT_MEASURED"}

def paired_report(base,replica,order):
    assert order==(["up","down"] if replica<=3 else ["down","up"]) and replica in range(1,6)
    rows={d:json.loads((base/d/"client/case-0/result.json").read_text(encoding="utf-8")) for d in order}
    assert all(row["status"]=="MEASURED_EXACT" and row["stop"] and row["server"]["stop"] and
               row["direction"]==d and row["normal_tcp300"]["fec_mode"]=="fixed6-p2"
               for d,row in rows.items())
    assert rows["up"]["server"]["server_identity"]["sha256"]==rows["down"]["server"]["server_identity"]["sha256"]
    results={d:{**row["cpu100"],"window_goodput_mbps":row["normal_tcp300"]["window_goodput_mbps"],
                "app_accepted_window_mbps":row["normal_tcp300"]["app_accepted_window_mbps"]}
             for d,row in rows.items()}
    status="CPU_COMPARABLE"
    delta_pct=None
    full_delta_pct=None
    if any(r["status"]!="CPU_SAME_BUSINESS_WINDOW" for r in results.values()):
        status="CPU_WINDOW_UNQUALIFIED"
    else:
        u,d=results["up"],results["down"]
        assert u["windows_process_identity"][1]!=d["windows_process_identity"][1]
        assert tuple(u["wsl_process_identity"][:2])!=tuple(d["wsl_process_identity"][:2])
        assert u["host"]["logical_cpus"]==d["host"]["logical_cpus"]
        delta_pct=100*abs(u["goodput_mbps"]-d["goodput_mbps"])/min(u["goodput_mbps"],d["goodput_mbps"])
        full_delta_pct=100*abs(u["window_goodput_mbps"]-d["window_goodput_mbps"])/min(u["window_goodput_mbps"],d["window_goodput_mbps"])
        if (max(delta_pct,full_delta_pct)>3 or any(not 97<=r[key]<=103 for r in (u,d) for key in
                ("goodput_mbps","window_goodput_mbps","app_accepted_window_mbps","sender_accepted_steady_mbps"))):
            status="CPU_DELIVERY_UNQUALIFIED"
    return {"status":status,"replica":replica,"runner_name":os.environ.get("RUNNER_NAME"),
        "order":order,"delta_steady_goodput_pct":delta_pct,"delta_window_goodput_pct":full_delta_pct,"arms":results,
        "throughput_gate":"both directions independently 97–103 Mbps accepted and delivered; <=3% difference in both full and CPU-interval received goodput",
        "aggregation":"Windows host includes guest; do not add WSL to host. App CPU is already inside host/guest.",
        "ack_causality":"NOT_MEASURED","dpc":"NOT_MEASURED"}

if __name__=="__main__":
    base=pathlib.Path(sys.argv[1])
    result=paired_report(base,int(sys.argv[2]),sys.argv[3].split(","))
    (base/"cpu100-pair.json").write_text(json.dumps(result,indent=2)+"\n",encoding="utf-8")
    print("WBD_CPU100_PAIR_RESULT "+json.dumps(result),flush=True)
