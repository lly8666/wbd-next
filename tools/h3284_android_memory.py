"""H3284: real, same-process Android CLI memory pressure and idle cooldown.

Reuses H3246 ordinary foreground UID traffic. No product knobs, allocator
trims, GC requests, process restarts, network rate, or modified routing.
"""
import json,os,re,subprocess,threading,time
from pathlib import Path
from statistics import median
from h3246_android_mixed import qualify as business_pressure,exact_server_pid,proc_stat
COOLDOWNS=(60,60,120)
BASELINE=20
CYCLES=3
TRAFFIC="org.wbdnext.roottraffic"
SELECTOR="WBD_H3284_MEMORY_RECLAIM"
FIELDS=("Rss","Pss","Private_Dirty","Private_Clean","Anonymous","SwapPss")
STATUS=("VmRSS","VmHWM","RssAnon","RssFile","RssShmem","VmData","VmSize","Threads")

def nums(text,names):
    return {k:int(v) for k,v in re.findall(r"(?m)^([A-Za-z_]+):\s+(\d+)(?:\s+kB)?\s*$",text) if k in names}

def proc_blob(pid):
    assert str(pid).isdecimal()
    return f"echo H3284_STATUS; cat /proc/{pid}/status; echo H3284_ROLLUP; cat /proc/{pid}/smaps_rollup; echo H3284_STAT; cat /proc/{pid}/stat"

def parse_proc(text):
    _,status=text.split("H3284_STATUS\n",1)
    status,rest=status.split("H3284_ROLLUP\n",1);rollup,stat=rest.split("H3284_STAT\n",1)
    fields=nums(rollup,FIELDS);st=nums(status,STATUS)
    assert all(k in fields for k in ("Rss","Pss","Private_Dirty","Anonymous")),rollup[:600]
    assert "VmRSS" in st and "Threads" in st, status[:600]
    t=stat[stat.rfind(")")+2:].split()
    return dict(rollup_kib=fields,status_kib=st,cpu_ticks=proc_stat(stat),start_ticks=int(t[19]),threads=st["Threads"])

def guest_proc(guest,pid):
    return parse_proc(guest("sh","-c",proc_blob(pid),timeout=15))

def host_proc(pid):
    return parse_proc(subprocess.check_output(["sudo","-n","sh","-c",proc_blob(pid)],text=True,timeout=12))

def meminfo(guest,pid):
    try:return dict(raw=guest("dumpsys","meminfo","-d",str(pid),timeout=16))
    except Exception as e:return dict(error=repr(e))

def app_pid(guest):
    try:
        t=guest("pidof",TRAFFIC,timeout=5).strip().split()
        return int(t[0]) if len(t)==1 and t[0].isdecimal() else None
    except Exception:return None

def vma_groups(guest,pid):
    # Exact VMA residency summaries: allocator labels may differ by Android
    # API, and Go/Rust anonymous virtual reservation is not resident memory.
    try:
        raw=guest("cat",f"/proc/{pid}/smaps",timeout=20)
        group="other";out={}
        for line in raw.splitlines():
            h=re.match(r"^[0-9a-f]+-[0-9a-f]+\s+\S+\s+\S+\s+\S+\s+\d+\s*(.*)$",line)
            if h:
                path=h[1]
                if path=="[heap]":group="heap"
                elif path.startswith("[anon:"):group=path
                elif not path:group="anonymous_unnamed"
                elif path.startswith("/"):group="file_backed"
                else:group="other"
                continue
            hits=nums(line,("Rss","Pss","Private_Dirty","Anonymous"))
            if hits:
                row=out.setdefault(group,{})
                for k,v in hits.items():row[k]=row.get(k,0)+v
        return out
    except Exception as e:return {"error":repr(e)}

def atomic_write(path,obj):
    tmp=path.with_suffix(".tmp");tmp.write_text(json.dumps(obj,indent=2));tmp.replace(path)

def read_reclaim_log(path):
    if not path.exists():return []
    return [l for l in path.read_text(errors="replace").splitlines() if "H3284_MEMORY_RECLAIM " in l or "H3284_MEMORY_RECLAIM_POLICY" in l]

def selector_readback(pid,spid,guest):
    def cmd(p):
        path=f"/proc/{p}/environ"
        return f"test -r {path} || exit 43; tr '\\000' '\\n' < {path} | grep -E '^{SELECTOR}=' || true; echo H3284_SELECTOR_READ_OK"
    c=guest("sh","-c",cmd(pid),timeout=10)
    sv=subprocess.check_output(["sudo","-n","sh","-c",cmd(spid)],text=True,timeout=10).strip()
    assert c.splitlines()==sv.splitlines()==["H3284_SELECTOR_READ_OK"],(c,sv)
    return dict(client="unset",server="unset")

def qualify(out,lease,net,server,guest_dir,*,adb,guest,wait_for,instrumentation_fields,traffic_class,origin_ns):
    d=out/"h3284-memory";d.mkdir()
    path=d/"curve.json";pid=int(guest("cat",guest_dir+"/pid").strip());spid=exact_server_pid(server.pid)
    arm=os.environ["H3284_ARM"];assert arm in ("baseline","candidate")
    source=os.environ["H3284_ARM_SOURCE"]
    selector=selector_readback(pid,spid,guest)
    state=dict(phase="connected_baseline",cycle=0)
    start=time.monotonic();rows=[];boundaries=[];business=[];events=[]
    known_log_count=0
    client_log=out/"android-root-client.log"
    initial=guest_proc(guest,pid);initial_server=host_proc(spid)
    fixed_identity=(initial["start_ticks"],initial_server["start_ticks"])
    stop=threading.Event();lock=threading.Lock()
    def snap(kind="periodic",rich=False):
        nonlocal known_log_count
        row=dict(t_s=round(time.monotonic()-start,3),phase=state["phase"],cycle=state["cycle"],kind=kind)
        try:
            c=guest_proc(guest,pid);sv=host_proc(spid)
            assert (c["start_ticks"],sv["start_ticks"])==fixed_identity
            row.update(client_pid=pid,server_pid=spid,client=c,server=sv)
            if rich:
                row["client_dumpsys"]=meminfo(guest,pid)
                ap=app_pid(guest);row["ordinary_traffic_app_pid"]=ap
                if ap is not None:row["ordinary_traffic_app_dumpsys"]=meminfo(guest,ap)
        except Exception as e:row["error"]=repr(e)
        with lock:
            rows.append(row)
            live_lines=read_reclaim_log(client_log)
            if len(live_lines)>known_log_count:
                for l in live_lines[known_log_count:]:
                    events.append(dict(t_observed_s=round(time.monotonic()-start,3),
                        phase=row["phase"],cycle=row["cycle"],line=l,client_sample=row.get("client")))
                known_log_count=len(live_lines)
        return row
    def watch():
        # smaps_rollup every 3s; one dumpsys view midway into each load,
        # no all-flow probe and no high-frequency Java diagnostic.
        last_rich=None
        while not stop.wait(3):
            cy=state["cycle"];rich=state["phase"]=="pressure" and cy!=last_rich and time.monotonic()-state.get("pressure_started",time.monotonic())>=9
            if rich:last_rich=cy
            snap(rich=rich)
    def boundary(name,rich=True,vma=False):
        row=snap(name,rich)
        assert "client" in row and "server" in row,row.get("error")
        if vma:row["client_vma_groups"]=vma_groups(guest,pid)
        boundaries.append(row);return row
    def alive():
        assert int(guest("cat",guest_dir+"/pid").strip())==pid
        assert server.poll() is None and exact_server_pid(server.pid)==spid
        assert guest_proc(guest,pid)["start_ticks"]==fixed_identity[0]
    def persist():
        with lock:
            atomic_write(path,dict(client_pid=pid,server_pid=spid,identity_start_ticks=fixed_identity,
                phase=state["phase"],arm=arm,source_sha=source,server_source_sha=os.environ["BASELINE_PRODUCT_SOURCE"],selector=selector,cycles=business.copy(),samples=rows.copy(),boundaries=boundaries.copy(),reclaim_events=events.copy(),
                scope="native Go/Rust client process; ordinary Android app is separate workload control; product GUI not launched",cooldown_seconds=list(COOLDOWNS),baseline_seconds=BASELINE))
    monitor=threading.Thread(target=watch,daemon=True);monitor.start()
    try:
        boundary("before_baseline",vma=True);time.sleep(BASELINE);alive()
        boundary("baseline_end",vma=True);persist()
        for cy in range(1,CYCLES+1):
            state.update(phase="pressure",cycle=cy,pressure_started=time.monotonic())
            case=d/f"cycle-{cy}";case.mkdir()
            os.environ["H3246_DIRECTION"]="down"
            boundary("pressure_start",rich=False)
            try:
                result=business_pressure(case,lease,net,server,guest_dir,adb=adb,guest=guest,
                    wait_for=wait_for,instrumentation_fields=instrumentation_fields,traffic_class=traffic_class,origin_ns=origin_ns)
                assert len(result)==1 and result[0]["tcp_exact"]
                r=result[0];business.append(dict(cycle=cy,tcp_mbps=r["tcp_mbps"],tcp_exact=r["tcp_exact"],tcp_total_bytes=r["tcp_total_bytes"],tcp_formal_bytes=r["tcp_formal_bytes"],cpu=r["cpu"],udp_sent=r["udp_sent"],udp_uplink_loss=r["udp_uplink_loss"],udp_downlink_loss=r["udp_downlink_loss"],ping=r["ping"]))
            except Exception as e:
                business.append(dict(cycle=cy,error=repr(e)))
            finally:os.environ.pop("H3246_DIRECTION",None)
            alive()
            boundary("pressure_after",rich=True)
            state["phase"]="cooldown"
            idle_started=time.monotonic()
            end=idle_started+COOLDOWNS[cy-1]
            checkpoint=False
            while time.monotonic()<end:
                time.sleep(min(5,max(0,end-time.monotonic())))
                assert server.poll() is None
                if cy==3 and not checkpoint and time.monotonic()-idle_started>=60:
                    boundary("cooldown_60s",rich=False);checkpoint=True;persist()
            alive();boundary("cooldown_end",vma=True);persist()
        state["phase"]="completed"
    finally:
        stop.set();monitor.join(20);persist()
    assert len(business)==CYCLES and all(x.get("tcp_exact") for x in business),business
    assert len([x for x in rows if "client" in x])>=30 and all(not x.get("error") for x in boundaries),boundaries
    assert len([x for x in boundaries if x["kind"]=="cooldown_end"])==CYCLES
    def vals(row,side):return {k:row[side]["rollup_kib"].get(k) for k in FIELDS}
    summary=dict(arm=arm,source_sha=source,server_source_sha=os.environ["BASELINE_PRODUCT_SOURCE"],selector=selector,client_pid=pid,server_pid=spid,baseline={side:vals(next(r for r in boundaries if r["kind"]=="baseline_end"),side) for side in ("client","server")},cycles=[])
    for cy in range(1,CYCLES+1):
        load=[r for r in rows if r["phase"]=="pressure" and r["cycle"]==cy and "client" in r]
        cool=[r for r in rows if r["phase"]=="cooldown" and r["cycle"]==cy and "client" in r]
        end=next(r for r in boundaries if r["cycle"]==cy and r["kind"]=="cooldown_end")
        assert len(load)>=2 and len(cool)>=5,(cy,len(load),len(cool))
        summary["cycles"].append(dict(cycle=cy,business=business[cy-1],sides={side:dict(peak={k:max(r[side]["rollup_kib"].get(k,0) for r in load) for k in FIELDS},cold_end=vals(end,side),cooldown_last3_median={k:median(r[side]["rollup_kib"].get(k,0) for r in cool[-3:]) for k in FIELDS}) for side in ("client","server")}))
    summary["reclaim_events"]=events
    atomic_write(d/"summary.json",summary)
    print("H3284_ANDROID_MEMORY",json.dumps(summary),flush=True)

def before_stop(out,server,guest_dir,*,guest):
    d=out/"h3284-memory";pid=int(guest("cat",guest_dir+"/pid").strip());spid=exact_server_pid(server.pid)
    atomic_write(d/"before-stop.json",dict(client_pid=pid,server_pid=spid,client=guest_proc(guest,pid),server=host_proc(spid),client_dumpsys=meminfo(guest,pid)))

def after_stop(out,server,client,guest_dir,*,guest):
    d=out/"h3284-memory";before=json.loads((d/"before-stop.json").read_text())
    pid,spid=before["client_pid"],before["server_pid"]
    raw=guest("sh","-c",f"if test -e /proc/{pid}/stat; then echo present; else echo absent; fi")
    lines=read_reclaim_log(out/"android-root-client.log")
    calls=[l for l in lines if "H3284_MEMORY_RECLAIM scope=process" in l]
    live=[l for l in calls if "reason=connected_idle" in l]
    retirement=[l for l in calls if "reason=last_retire" in l]
    arm=os.environ["H3284_ARM"]
    def fields(l):return dict(re.findall(r"([a-z_]+)=([^\s]+)",l))
    parsed=[fields(l) for l in live]
    physical=[int(x["anon_before_kib"])-int(x["anon_after_kib"]) for x in parsed if x.get("anon_before_kib","").isdigit() and x.get("anon_after_kib","").isdigit()]
    row=dict(arm=arm,source_sha=os.environ["H3284_ARM_SOURCE"],client_pid=pid,server_pid=spid,client_process=raw,server_process="present" if Path(f"/proc/{spid}/stat").exists() else "absent",client_exit=client.returncode,server_exit=server.returncode,
        policy=[l for l in lines if "H3284_MEMORY_RECLAIM_POLICY" in l],connected_idle_calls=live,last_retire_calls=retirement,anon_released_kib=physical,
        physical_reclaim_observed=any(x>0 for x in physical))
    atomic_write(d/"after-stop.json",row)
    print("H3284_ANDROID_RECLAIM_WITNESS",json.dumps(row),flush=True)
    assert row["client_process"]==row["server_process"]=="absent" and row["client_exit"]==row["server_exit"]==0,row
    if arm=="baseline":assert not calls,row
