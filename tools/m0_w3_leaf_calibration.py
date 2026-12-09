"""Metadata-only smoke of the lab's owned netem leaf; stdout is aggregate JSON."""
import ipaddress, json, os, pathlib, re, secrets, select, signal, socket, subprocess, sys, time

DEVS=("l4router0","eth0")
LIMIT=262144
HANDLE=0x420000
RAW_LIMIT=2_000_000
ENQUEUE_FIELDS='handle=sch->handle:u32 idx=sch->dev_queue->dev->ifindex:s32 nsid=sch->dev_queue->dev->nd_net.net->ns.inum:u32'

class NotUsable(Exception):
    pass

def require(ok,code):
    if not ok:raise NotUsable(code)

def emit(value):
    print(json.dumps(value,separators=(",",":")),flush=True)

def text(path,value,append=False):
    with path.open("a" if append else "w",encoding="ascii") as f:
        f.write(value+"\n")

def snapshot(jitter,devices=DEVS):
    out={}
    for d in devices:
        raw=subprocess.check_output(["tc","-j","-s","qdisc","show","dev",d],timeout=2,stderr=subprocess.DEVNULL)
        qs=[q for q in json.loads(raw) if q["kind"]=="netem"]
        require(len(qs)==1,"NOT_OWNED_LEAF")
        q=qs[0];o=q["options"];delay=o["delay"]
        require(q["handle"]=="42:" and q["parent"]=="41:2" and o["limit"]==LIMIT,"NOT_OWNED_LEAF")
        require(delay["delay"]==.2 and delay.get("jitter",0)==jitter and
            delay.get("correlation",0)==(.5 if jitter else 0) and
            not any(k.startswith("loss") for k in o),"WRONG_LIVE_DELAY")
        out[d]={k:int(q[k]) for k in ("packets","drops","qlen","backlog")}
    return out

def drained(q):
    return all(not s["qlen"] and not s["backlog"] for s in q.values())

def rundown(jitter):
    end=time.monotonic()+2
    while time.monotonic()<end:
        a=snapshot(jitter)
        if drained(a):
            time.sleep(.04)
            if a==snapshot(jitter):return a
        time.sleep(.025)
    raise NotUsable("NOT_QUIESCENT_LEAF")

def account(raw,stat,matched_names,dev_by_index,deltas):
    head=re.search(r"entries-in-buffer/entries-written:\s*(\d+)/(\d+)",raw)
    require(head is not None,"TRACE_HEADER_MISSING")
    n,w=map(int,head.groups())
    require(n==w,"TRACE_EVENT_LOSS")
    require(stat and all(set(row)=={"overrun","commit overrun","dropped events"} and
        not any(row.values()) for row in stat),"TRACE_BUFFER_LOSS_OR_UNACCOUNTED")
    pending={d:{} for d in DEVS}; order={d:[] for d in DEVS}; pre={d:0 for d in DEVS}
    times={d:[None,None] for d in DEVS};ties={d:0 for d in DEVS}
    seen=0
    for ln in raw.splitlines():
        if not ln.strip() or ln.startswith("#"):continue
        m=re.search(r"\[(\d+)\]\s+\S+\s+(\d+)\.(\d{6,9}):\s+(\w+):",ln)
        require(m is not None and m[4] in matched_names,"TRACE_ROW_FORMAT")
        phase=matched_names.index(m[4]);cpu=int(m[1])
        ts=int(m[2])*1_000_000_000+int(m[3].ljust(9,"0"))
        p=re.search(r"\bskb=(0x[0-9a-fA-F]+)\b",ln);q=re.search(r"\bidx=(\d+)\b",ln)
        require(p is not None and q is not None and int(q[1]) in dev_by_index,"TRACE_ROW_ID")
        d=dev_by_index[int(q[1])];skb=int(p[1],16)
        require(skb!=0,"TRACE_NULL_ID")
        prior=times[d][phase]
        if prior is not None:
            require(ts>=prior[0],"NON_MONOTONIC_TRACE")
            ties[d]+=int(prior[0]==ts and prior[1]!=cpu)
        times[d][phase]=(ts,cpu);seen+=1
        if phase==0:
            require(skb not in pending[d],"UNPAIRED_OR_ALIAS_ENQUEUE")
            pending[d][skb]=(pre[d],ts);pre[d]+=1
        else:
            require(skb in pending[d],"UNPAIRED_DEQUEUE")
            rank,start=pending[d].pop(skb)
            require(ts>=start,"NEGATIVE_LEAF_DELAY")
            order[d].append((rank,ts-start))
    require(seen==n,"TRACE_TOTAL_MISMATCH")
    result={}
    for d in DEVS:
        n=len(order[d]);stats=deltas[d]
        require(not pending[d] and n==pre[d]==stats["packets"] and n>=30 and
            stats["drops"]==0,"LEAF_COUNT_MISMATCH_OR_INSUFFICIENT")
        delays=sorted(ns for _,ns in order[d]);highest=-1;moved=0
        for rank,_ in order[d]:
            moved+=int(rank<highest);highest=max(highest,rank)
        def ms(q):return round(delays[min(n-1,int(q*(n-1)))]/1_000_000,3)
        result[d]={"matched":n,"qdisc_packets":stats["packets"],"qdisc_drops":stats["drops"],
            "leaf_ms":{"min":ms(0),"p10":ms(.1),"p50":ms(.5),"p90":ms(.9),"p99":ms(.99),"max":ms(1)},
            "post_rank_late_count":moved if not ties[d] else None,"cross_cpu_timestamp_ties":ties[d]}
    return result

def observe(jitter,*,prequalification=False):
    group="wbd_leaf_"+secrets.token_hex(5)
    names=(group+"_en",group+"_de")
    status={"status":"NOT_RUN","cleanup":True,"kernel":os.uname().release}
    root=next((p for p in map(pathlib.Path,("/sys/kernel/tracing","/sys/kernel/debug/tracing"))
        if (p/"kprobe_events").is_file() and (p/"instances").is_dir()),None)
    if root is None:return {**status,"status":"NOT_RUN_NO_EXISTING_TRACEFS"}
    if not pathlib.Path("/sys/kernel/btf/sch_netem").is_file():
        return {**status,"status":"NOT_RUN_NO_EXISTING_NETEM_BTF"}
    inst=root/"instances"/group;created=[];own=False;armed=False
    ix={socket.if_nametoindex(d):d for d in DEVS}
    ns=os.stat("/proc/self/ns/net").st_ino
    # Typed stock BTF args; kernel-side match on this namespace and both actual netem leaves.
    fields=ENQUEUE_FIELDS
    filt=f"handle == {HANDLE} && nsid == {ns} && ("+" || ".join(f"idx == {i}" for i in ix)+") && skb != 0"
    stage="INSTANCE_CREATE"
    def op(name):
        if prequalification:emit({"op":name,"status":"BEGIN"})
        return name if prequalification else stage
    def done(name):
        if prequalification:emit({"op":name,"status":"OK"})
    try:
        inst.mkdir();own=True
        text(inst/"tracing_on","0");text(inst/"trace_clock","mono")
        require("[mono]" in (inst/"trace_clock").read_text(),"NO_MONOTONIC_TRACE_CLOCK")
        cpus=len(list((inst/"per_cpu").glob("cpu[0-9]*")))
        require(1<=cpus<=32,"UNQUALIFIED_TRACE_CPU_COUNT")
        text(inst/"buffer_size_kb",str(min(1024,8192//cpus)));text(inst/"options"/"overwrite","0")
        stage="NETEM_BTF_PROBE_REGISTRATION"
        if prequalification:require((inst/"tracing_on").read_text().strip()=="0","TRACING_NOT_DISABLED")
        for spec,name in zip(("p","r64"),names):
            if spec=="p":fun,identity,side="netem_enqueue","skb","ENQUEUE"
            else:fun,identity,side="netem_dequeue","$retval","DEQUEUE_RETURN"
            stage=op(side+"_REGISTER")
            text(root/"kprobe_events",f"{spec}:{group}/{name} {fun} skb={identity}:x64 {fields}",True);created.append(name)
            done(stage)
            ev=inst/"events"/group/name
            stage=op(side+"_FILTER");text(ev/"filter",filt)
            if prequalification:require((ev/"filter").read_text().strip() not in ("","none"),"FILTER_NOT_ACTIVE")
            done(stage)
            stage=op(side+"_ENABLE");text(ev/"enable","1")
            if prequalification:require((ev/"enable").read_text().strip()=="1","ENABLE_NOT_ACTIVE")
            done(stage)
        if prequalification:
            require((inst/"tracing_on").read_text().strip()=="0","TRACING_NOT_DISABLED")
            status.update(status="PREQUALIFIED_NO_LOAD",tracing_started=False)
            return status
        stage="COUNTERS_AT_ARM"
        before=rundown(jitter)
        text(inst/"tracing_on","1");armed=True
        require(snapshot(jitter)==before,"ARM_BOUNDARY_ACTIVITY")
        emit({"status":"READY","clock":"mono","kernel":status["kernel"]})
        stage="READOUT"
        require(bool(select.select([sys.stdin],[],[],28)[0]) and sys.stdin.readline()=="stop\n","ABORT_OR_TIMEOUT")
        after=rundown(jitter);text(inst/"tracing_on","0");armed=False
        require(after==snapshot(jitter),"STOP_BOUNDARY_ACTIVITY")
        stats=[]
        for f in (inst/"per_cpu").glob("cpu*/stats"):
            stats.append({k:int(v) for k,v in re.findall(r"^(overrun|commit overrun|dropped events):\s*(\d+)",f.read_text(),re.M)})
        kstat={}
        for ln in (root/"kprobe_profile").read_text().splitlines():
            words=ln.split()
            if len(words)==3 and words[0] in names:kstat[words[0]]=int(words[2])
        require(set(kstat)==set(names) and not any(kstat.values()),"KPROBE_LOSS_OR_UNACCOUNTED")
        with (inst/"trace").open(encoding="ascii") as f:raw=f.read(RAW_LIMIT+1)
        require(len(raw)<=RAW_LIMIT,"TRACE_READ_CAP")
        delta={d:{k:after[d][k]-before[d][k] for k in ("packets","drops")} for d in DEVS}
        result=account(raw,stats,names,ix,delta)
        status.update(status="METROLOGY_EXACT",clock="mono",leaves=result,
            order_qualified=all(not q["cross_cpu_timestamp_ties"] for q in result.values()),
            kprobe_missed=0,trace_ring_losses=0)
    except NotUsable as e:
        status["status"]="NOT_USABLE_"+str(e)
    except (OSError,ValueError,KeyError,subprocess.SubprocessError) as e:
        status.update(status="NOT_RUN_"+stage,error_type=type(e).__name__,errno=getattr(e,"errno",None))
    finally:
        if own:
            try:
                if armed:text(inst/"tracing_on","0")
                for name in created:
                    e=inst/"events"/group/name/"enable"
                    if e.is_file():text(e,"0")
                inst.rmdir()
            except OSError:status["cleanup"]=False
        for name in reversed(created):
            try:text(root/"kprobe_events",f"-:{group}/{name}",True)
            except OSError:status["cleanup"]=False
        if own and inst.exists():status["cleanup"]=False
        if created or (prequalification and own):
            try:
                if any(group+"/" in x for x in (root/"kprobe_events").read_text().splitlines()):status["cleanup"]=False
            except OSError:status["cleanup"]=False
        if prequalification:
            status["tracing_started"]=False
            emit({"op":"OWNED_TRACE_TEARDOWN","status":"OK" if status["cleanup"] else "FAILED"})
    return status

def prequalify(host):
    # This never starts the normal product or a measurement arm.
    import m0_w3_wsl_l4_path as path
    from shutil import which
    host=str(ipaddress.IPv4Address(host))
    result={"status":"NOT_RUN_EXISTING_STOCK_TOOLS","shape_restored":True,"business_started":False}
    if not all(which(cmd) for cmd in ("tc","ip","sudo")):return result
    stage="TOPOLOGY_OWNERSHIP"
    before=None
    try:
        baseline=lambda: json.loads(path.h.root("tc","-j","qdisc","show","dev","eth0").stdout)
        before=baseline()
        require(bool(before) and all(q["handle"]=="0:" for q in before),"FOREIGN_ETH0_QDISC")
        require(path.VETH not in {name for _,name in socket.if_nameindex()} and
            all(row.split()[0]!=path.h.NODE for row in path.h.root("ip","netns","list").stdout.splitlines() if row.strip()),
            "FOREIGN_TOPOLOGY")
        stage="LAYOUT_ONLY"
        path.configure(host,layout_only=True)
        stage="OWNED_LEAF_LAYOUT"
        path.shape(host,loss_free=True,keep_jitter=True)
        q0=snapshot(.02)
        require(not any(any(values.values()) for values in q0.values()),"NONZERO_INITIAL_LEAF")
        result.update(observe(.02,prequalification=True))
        q1=snapshot(.02)
        result["leaf_counters_unchanged"]=q0==q1
        if q0!=q1:result["status"]="NOT_USABLE_LEAF_TRAFFIC_IN_PREFLIGHT"
    except NotUsable as e:
        result["status"]="NOT_RUN_"+str(e)
    except (OSError,ValueError,RuntimeError,subprocess.SubprocessError):
        result["status"]="NOT_RUN_"+stage
    finally:
        try:
            owned=path._owned
            if owned:path.teardown()
            if owned:
                result["shape_restored"]=before==baseline() and path.VETH not in {name for _,name in socket.if_nameindex()} and all(
                    row.split()[0]!=path.h.NODE for row in path.h.root("ip","netns","list").stdout.splitlines() if row.strip())
        except (OSError,ValueError,RuntimeError,subprocess.SubprocessError):
            result["shape_restored"]=False
    return result

# Stock trace_probe.c logs registration failures to the shared error ring.
# Consume just an exact newly owned command; never emit unrelated entries or raw text.
REASON_CODES={
    "Invalid probed address or symbol":"INVALID_SYMBOL",
    "The symbol is not unique":"AMBIGUOUS_SYMBOL",
    "BTF is not available or not supported":"BTF_UNSUPPORTED_AT_PROBE",
    "No BTF entry for this probe point":"BTF_FUNCTION_ENTRY_MISSING",
    "This variable is not found at this probe point":"BTF_ARGUMENT_MISSING",
    "This is not a pointer to union/structure.":"BTF_NOT_POINTER_STRUCT",
    "This field is not found.":"BTF_FIELD_MISSING",
    "Failed to get BTF type info.":"BTF_TYPE_LOOKUP_FAILED",
    "Unknown type is specified":"UNKNOWN_FETCH_TYPE",
    "Invalid fetch argument":"INVALID_FETCH_ARGUMENT",
    "Probe point is not an instruction boundary":"INVALID_INSTRUCTION_BOUNDARY",
    "Failed to register probe event":"REGISTRATION_REFUSED",
    "Dereference is too much nested":"DEREFERENCE_DEPTH",
}
SLOTS=("EVENT","SYMBOL","SKB_EXPRESSION","QDISC_HANDLE","IFINDEX","NETNS")

def own_parser_reason(stream,command):
    category=None;matches=[];is_own=False;total=0
    for line in stream:
        total+=len(line)
        if total>65536:return {"parser_reason":"UNAVAILABLE_SIZE_BOUND"}
        s=line.rstrip("\r\n")
        if is_own:
            caret=re.fullmatch(r"( +)\^",s)
            result={"parser_reason":category}
            if caret is not None:
                pos=len(caret[1])-len("  Command: ")
                for arg,slot in zip(re.finditer(r"\S+",command),SLOTS):
                    if arg.start()<=pos<arg.end():result["parser_slot"]=slot;break
            matches.append(result)
            is_own=False
        header=re.fullmatch(r"\[\s*\d+\.\d+\]\s+trace_kprobe: error: (.+)",s)
        if header:
            category=REASON_CODES.get(header[1],"UNAVAILABLE_NOT_ALLOWLISTED")
        elif category is not None and s=="  Command: "+command:
            is_own=True
        else:
            category=None
    return matches[0] if len(matches)==1 else {"parser_reason":"UNAVAILABLE_NO_UNIQUE_OWN_RECORD"}

def inspect_registration():
    result={"status":"NOT_RUN_NO_EXISTING_TRACEFS","tracing_started":False,"attempts":0,"trace_event_absent":True}
    root=next((p for p in map(pathlib.Path,("/sys/kernel/tracing","/sys/kernel/debug/tracing"))
        if (p/"kprobe_events").is_file() and (p/"error_log").is_file()),None)
    if root is None:return result
    if not pathlib.Path("/sys/kernel/btf/sch_netem").is_file():
        return {**result,"status":"NOT_RUN_NO_EXISTING_NETEM_BTF"}
    group="wbd_leaf_"+secrets.token_hex(10);name=group+"_en"
    group_dir=root/"events"/group;event=group_dir/name
    if group_dir.exists():return {**result,"status":"NOT_RUN_FOREIGN_EVENT_GROUP"}
    command=f"p:{group}/{name} netem_enqueue skb=skb:x64 {ENQUEUE_FIELDS}"
    try:
        ring=(root/"error_log").open(encoding="ascii",errors="replace")
    except OSError:
        return {**result,"status":"NOT_RUN_ERROR_RING_UNAVAILABLE"}
    try:
        with ring:
            emit({"op":"ENQUEUE_REGISTER","status":"BEGIN","tracing_started":False})
            result["attempts"]=1
            try:
                text(root/"kprobe_events",command,True)
            except OSError as e:
                result.update(status="NOT_RUN_ENQUEUE_REGISTER",errno=e.errno)
                try:result.update(own_parser_reason(ring,command))
                except OSError:result["parser_reason"]="UNAVAILABLE_READ_FAILED"
            else:
                disabled=(event/"enable").is_file() and (event/"enable").read_text().strip()=="0"
                result.update(status="REGISTERED_DISABLED_NO_LOAD" if disabled else "NOT_USABLE_EVENT_DISABLED_UNVERIFIED",
                    event_disabled=disabled)
    finally:
        try:
            if event.exists():text(root/"kprobe_events",f"-:{group}/{name}",True)
            result["trace_event_absent"]=not event.exists() and not group_dir.exists()
        except OSError:
            result["trace_event_absent"]=False
        emit({"op":"OWNED_TRACE_TEARDOWN","status":"OK" if result["trace_event_absent"] else "FAILED"})
    return result

def prequalify_reason(host):
    import m0_w3_wsl_l4_path as path
    from shutil import which
    host=str(ipaddress.IPv4Address(host))
    result={"status":"NOT_RUN_EXISTING_STOCK_TOOLS","business_started":False,"tracing_started":False,
        "eth0_shape_touched":False,"attempts":0}
    if not all(which(cmd) for cmd in ("tc","ip","sudo")):return result
    devices=(path.VETH,)
    baseline=lambda: json.loads(path.h.root("tc","-j","qdisc","show","dev","eth0").stdout)
    veth_absent=lambda: path.VETH not in {name for _,name in socket.if_nameindex()}
    ns_absent=lambda: all(row.split()[0]!=path.h.NODE for row in path.h.root("ip","netns","list").stdout.splitlines() if row.strip())
    before=None;stage="BASELINE"
    try:
        before=baseline()
        require(bool(before) and veth_absent() and ns_absent(),"FOREIGN_OR_UNVERIFIABLE_LAYOUT")
        stage="OWNED_VETH_LAYOUT"
        path.configure(host,layout_only=True)
        path.shape(host,loss_free=True,keep_jitter=True,devices=devices)
        q0=snapshot(.02,devices)
        require(not any(any(row.values()) for row in q0.values()),"NONZERO_OWNED_LEAF")
        stage="ONE_DISABLED_REGISTRATION"
        result.update(inspect_registration())
        result["owned_leaf_counters_unchanged"]=q0==snapshot(.02,devices)
    except NotUsable as e:
        result["status"]="NOT_RUN_"+str(e)
    except (OSError,ValueError,RuntimeError,subprocess.SubprocessError) as e:
        result.update(status="NOT_RUN_"+stage,errno=getattr(e,"errno",None))
    finally:
        try:
            if path._owned:path.teardown(devices=devices)
            result["topology_teardown_ok"]=True
        except (OSError,ValueError,RuntimeError,subprocess.SubprocessError):
            result["topology_teardown_ok"]=False
        for name,check in (
            ("eth0_qdisc_equal",lambda: before is not None and before==baseline()),
            ("veth_absent",veth_absent),("namespace_absent",ns_absent)):
            try:result[name]=check()
            except (OSError,ValueError,RuntimeError,subprocess.SubprocessError):result[name]=None
        result["shape_restored"]=all(result[k] is True for k in
            ("topology_teardown_ok","eth0_qdisc_equal","veth_absent","namespace_absent"))
    return result

def cancel(*_):
    raise NotUsable("INTERRUPTED")

if __name__=="__main__":
    signal.signal(signal.SIGTERM,cancel);signal.signal(signal.SIGINT,cancel)
    if sys.argv[1]=="prequalify-reason":
        r=prequalify_reason(sys.argv[2]);emit(r)
        sys.exit(0 if r["status"]=="REGISTERED_DISABLED_NO_LOAD" and r["shape_restored"] and r["trace_event_absent"] and r["owned_leaf_counters_unchanged"] else 2)
    if sys.argv[1]=="prequalify":
        r=prequalify(sys.argv[2]);emit(r)
        sys.exit(0 if r["status"]=="PREQUALIFIED_NO_LOAD" and r["cleanup"] and r["shape_restored"] else 2)
    emit(observe({"jitter20":.02,"constant":0}[sys.argv[1]]))
