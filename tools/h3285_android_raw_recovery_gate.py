#!/usr/bin/env python3
"""Offline H3285 Android actual long-run acceptance. No product controls."""
import json,re,sys,statistics
from pathlib import Path
def kv(s):return dict(re.findall(r"([A-Za-z_][A-Za-z_0-9]*)=([^\s]+)",s))
def max_zero(rows):
    best=n=0
    for x in rows:
        n=n+1 if not x else 0;best=max(n,best)
    return best
def raw_snapshot(s):
    raw,_,rest=s.partition("H3285_FDS");fd,_,route=rest.partition("H3285_ROUTE")
    owned=set(re.findall(r"socket:\[(\d+)\]",fd));rows={}
    for l in raw.splitlines():
        p=l.split()
        if len(p)<10 or ":" not in p[4] or not p[9].isdigit() or p[9] not in owned:continue
        try:tx,rx=(int(x,16) for x in p[4].split(":"))
        except ValueError:continue
        rows[p[9]]=dict(tx_bytes=tx,rx_bytes=rx,local=p[1])
    return dict(owned_raw=rows,route=route.strip())
def run(root):
    d=root/"h3246-up";r=json.loads((d/"receipt.json").read_text())
    assert r["direction"]=="up" and r["seconds"]==110
    a,b=r["app"],r["origin"]
    bins=[sum(x["bins"][i] for x in b["tcp"]) for i in range(110)]
    tx_exact=all(x["bytes"]==y["bytes"]>0 and x["sha256"]==y["sha256"] and x["eof"] and y["eof"] for x,y in zip(a["tcp"],b["tcp"])) and len(a["tcp"])==len(b["tcp"])==2
    udp_expected=5500;udp_origin=set(b["udp"]["seen"]);udp_echo=set(a["udp"]["seqs"])
    tail_offer=len([n for n in udp_origin if n>=5000]);tail_echo=len([n for n in udp_echo if n>=5000])
    ping=r["ping"];ping_seqs={int(n) for n in re.findall(r"icmp_seq=(\d+)",ping["raw"])}
    short={x["i"] for x in a["short"] if x.get("exact")} & {x["i"] for x in b["short"] if x.get("exact")}
    ss=json.loads((d/"cpu.json").read_text());gate=b["gate_monotonic_ns"]
    snapshots=[dict(t=(x["ns"]-gate)/1e9,**raw_snapshot(x["android_kernel_raw_snapshot"])) for x in ss if "android_kernel_raw_snapshot" in x]
    load_samples=[x for x in ss if "server_ticks" in x and gate<=x["ns"]<=gate+110_000_000_000]
    dt=(load_samples[-1]["ns"]-load_samples[0]["ns"])/1e9 if len(load_samples)>1 else 0
    cpu={role:(load_samples[-1][field]-load_samples[0][field])/100/dt for role,field in (("server","server_ticks"),("client","client_ticks"))} if dt>0 else {}
    event_rows=json.loads((d/"h3285-health-events.json").read_text())
    raw_events=[dict(t=x.get("t"),role=x["role"],fields=kv(x["line"]),line=x["line"]) for x in event_rows if "H3285_ANDROID_RAW_" in x["line"] or "H3285_RAW_STALL_" in x["line"]]
    logs={role:(root/f).read_text(errors="replace") for role,f in (("client","android-root-client.log"),("server","linux-server.log"))}
    terminal=[l for s in logs.values() for l in s.splitlines() if "H3285_HEALTH_TERMINAL" in l or "authenticated-rust-normal-health90" in l]
    stop={role:[l for l in t.splitlines() if "STOP_DRAINED" in l or "H3285_RAW_STALL_" in l and "STOP " in l] for role,t in logs.items()}
    h=json.loads((d/"h3285-health-verdict.json").read_text())
    business={"tcp_exact":tx_exact,"positive_seconds":sum(x>0 for x in bins),"max_zero_seconds":max_zero(bins),"last10_positive":sum(x>0 for x in bins[-10:]),"last20_positive":sum(x>0 for x in bins[-20:]),"receiver_bytes_per_second":bins,
              "udp_offered":a["udp"]["sent"],"udp_echo":len(udp_echo),"last10_udp_origin":tail_offer,"last10_udp_echo":tail_echo,
              "udp_p99_ms":r["udp_echo_p99_ms"],"ping_sent":ping["sent"],"ping_received":ping["received"],"ping_last10":sum(n>=101 for n in ping_seqs),"ping_p99_ms":ping["p99"],
              "short_exact":len(short),"short_by2":sum(x.get("exact") and x["i"] in short and x["elapsed_ms"]<=2000 for x in a["short"]),"cpu_cores":cpu,"loaded_cpu_samples":len(load_samples)}
    selector=json.loads((root/"h3261-selector.json").read_text())
    guards={"exact_business":tx_exact and len(short)==8 and a["udp"]["sent"]>=.95*udp_expected and len(udp_echo)>=.90*udp_expected and tail_echo>=450 and ping["sent"]>=105 and ping["received"]>=99 and sum(n>=101 for n in ping_seqs)>=9,
            "continuous_delivery":business["max_zero_seconds"]<5 and business["last20_positive"]>=17 and sum(x>0 for x in bins[-3:])>=2,
            "actual_health_both":h["actual_direction_count"]==2,"no_false_retire":not terminal,
            "owned_stop":any("V4_PUBLIC_NATIVE_STOP_DRAINED role=client" in l for l in stop["client"]) and any("V4_PUBLIC_MIXED_NORMAL_STOP_DRAINED" in l for l in stop["server"]),
            "default_selector":selector["arm"]=="default" and selector["client"]=={} and selector["server_launch"]=={},
            "actual_selected_backend":bool(re.search(r"WBD_CLIENT_QOS_APPLIED server=false [^\n]*carrier=normal backend=raw",logs["client"])) and bool(re.search(r"WBD_CLIENT_QOS_APPLIED server=true [^\n]*carrier=normal backend=l4",logs["server"])),
            "actual_cpu_and_raw_samples":len(load_samples)>=90 and len(snapshots)>=18 and all(z["owned_raw"] for z in snapshots)}
    # Separate detection, actual fresh socket replacement and subsequent
    # genuine copy; a mere call or old backlog alone is not recovery.
    detected=[x for x in raw_events if "H3285_RAW_STALL_DETECTED " in x["line"] and x["role"]=="android-root-client.log"]
    replacements=[x for x in raw_events if "H3285_RAW_STALL_RECOVERY " in x["line"] and x["role"]=="android-root-client.log"]
    copies=[x for x in raw_events if "H3285_RAW_STALL_RECOVERY_COPY " in x["line"] and x["role"]=="android-root-client.log"]
    proof=[]
    for x in replacements:
        if x.get("t") is None or not 0<=x["t"]<=110:continue
        f=x["fields"]
        if f.get("result")!="reopened" or f.get("old_fence")!="drained" or not all(k in f for k in ("old_fd","new_fd","generation","old_outq","new_outq")):continue
        def asint(v):
            m=re.search(r"-?\d+",v);return int(m.group()) if m else -1
        old,new=asint(f["old_outq"]),asint(f["new_outq"])
        old_buf,new_buf=asint(f.get("old_sndbuf","-1")),asint(f.get("new_sndbuf","-1"))
        if old<=0 or new!=0 or old_buf<=0 or old_buf!=new_buf or old*10<old_buf*9 or asint(f.get("route_mtu","-1"))<=0 or f["old_fd"]==f["new_fd"]:continue
        copy=[y for y in copies if x["t"]-1<=y["t"]<=112 and y["fields"].get("fd")==f["new_fd"] and y["fields"].get("generation")==f["generation"] and asint(y["fields"].get("copied","0"))>0]
        d0=[y for y in detected if y["t"]<=x["t"]+1 and x["t"]-y["t"]<8 and y["fields"].get("fd")==f["old_fd"] and y["fields"].get("generation")==f["generation"] and asint(y["fields"].get("samples","0"))>=5 and asint(y["fields"].get("age_ms","0"))>=2000 and re.search(r"poll_writable:\s*false",y["line"]) and re.search(r"poll_error:\s*false",y["line"])]
        if copy and d0:proof.append(dict(detected=d0[-1],replacement=x,copy=copy[0],observed_gap_s=max(0,copy[0]["t"]-x["t"])))
    changed=[]
    for i,z0 in enumerate(snapshots):
        for z1 in snapshots[i+1:i+4]:
            old=set(z0["owned_raw"]);new=set(z1["owned_raw"])
            if old-new and new-old and any(z0["owned_raw"][k]["tx_bytes"]>0 for k in old-new):
                changed.append(dict(before=z0,after=z1));break
    state="actual_recovered" if proof else "not_triggered" if not any(x.get("t") is not None and 0<=x["t"]<=110 for x in detected) else "trigger_or_copy_unproven"
    stop_rows=[kv(l) for l in logs["client"].splitlines() if "H3285_RAW_STALL_RECOVERY_STOP " in l and "role=client" in l]
    guards["recovery_stop_counter_consistent"]=bool(stop_rows) and all(0<=int(z.get("reopened","-1"))<=int(z.get("attempts","-1"))<=3 for z in stop_rows) and sum(int(z["reopened"]) for z in stop_rows)==sum("H3285_RAW_STALL_RECOVERY " in l and "result=reopened" in l for l in logs["client"].splitlines())
    loaded_reopens=[x for x in replacements if x.get("t") is not None and 0<=x["t"]<=110 and x["fields"].get("result")=="reopened"]
    guards["all_actual_loaded_reopens_proved"]=len(loaded_reopens)==len(proof)
    guards["actual_safe_fd_recovery"]=state=="actual_recovered"
    linked_changes=[y for y in changed if any(y["before"]["t"]-2<=p["replacement"]["t"]<=y["after"]["t"]+2 for p in proof)]
    guards["independent_raw_inode_transition"]=bool(linked_changes) and all(any(y["before"]["t"]-2<=p["replacement"]["t"]<=y["after"]["t"]+2 for y in linked_changes) for p in proof) if proof else False
    profile=sys.argv[2] if len(sys.argv)>2 else "unknown"
    if profile=="normal-fixed4":
        cm=re.search(r"V4_PUBLIC_FEC2_READBACK role=client mode=fixed requested=(\d+) applied=(\d+) profile=6 pending=false",logs["client"])
        sm=re.search(r"V4_PUBLIC_MIXED_NORMAL_FEC_EFFECTIVE mode=fixed profile=6 requested=(\d+) applied=(\d+)",logs["server"])
        guards["actual_fec6"]=bool(cm and sm and cm[1]==cm[2] and int(cm[2])>0 and sm[1]==sm[2] and int(sm[2])>0)
    # No-trigger Off is honest if all business and control are healthy; Fixed6
    # is the recovery reproducer, so no trigger is unqualified mechanism.
    required=[v for k,v in guards.items() if k not in ("actual_safe_fd_recovery","independent_raw_inode_transition")]
    qualified=all(required) and ((bool(proof) and guards["independent_raw_inode_transition"]) or (profile=="normal4" and state=="not_triggered"))
    out=dict(recovery_state=state,recovery_proofs=proof,raw_inode_transitions=changed,linked_raw_inode_transitions=linked_changes,qualification=qualified,recovery_stop=stop_rows,business=business,guards=guards,health=h["directions"],raw_events=raw_events,raw_snapshots=snapshots,terminal=terminal,stop=stop)
    (root/"h3285-recovery-verdict.json").write_text(json.dumps(out,indent=2)+"\n")
    print("H3285_ANDROID_RECOVERY_BUSINESS "+json.dumps({"business":{k:v for k,v in business.items() if k!="receiver_bytes_per_second"},"guards":guards,"recovery_state":state,"actual_recovered_events":len(proof),"inode_changes":len(changed),"qualification":qualified}),flush=True)
    assert qualified,"recovery/business actual qualification failed"
    return out
if __name__=="__main__":
    run(Path(sys.argv[1]))
