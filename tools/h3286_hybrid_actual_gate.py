#!/usr/bin/env python3
"""H3286 actual qualification: never equate group delivery with a lane receipt."""
import json, re, sys
from pathlib import Path

def read(p):
    return p.read_text(errors="replace") if p.exists() else ""
def load(p):
    return json.loads(read(p))
def kv(s):
    return dict(re.findall(r"([A-Za-z_][A-Za-z_0-9]*)=([^\s]+)",s))
def maxzero(a):
    n=best=0
    for x in a:
        n=n+1 if x<=0 else 0
        best=max(best,n)
    return best
def pause_gate(p,gate_ns):
    counters=[l for l in p.get("counters","").splitlines() if "h3286-reverse-pause" in l]
    drop=sum(int(l.split()[0]) for l in counters if l.split()[0].isdigit())
    a=(p.get("installed_ns",0)-gate_ns)/1e9
    b=(p.get("removed_ns",0)-gate_ns)/1e9
    return dict(start_s=a,end_s=b,dropped_packets=drop,pass_actual=not p.get("error") and drop>0 and 5<a<b<90 and 1.8<=b-a<=8)
def raw_snapshot(s):
    raw,_,rest=s.partition("H3285_FDS");fd,_,route=rest.partition("H3285_ROUTE")
    owned=set(re.findall(r"socket:\[(\d+)\]",fd))
    fdmap={m.group(1):m.group(2) for m in re.finditer(r"\b(\d+)\s+->\s+socket:\[(\d+)\]",fd)}
    rows={}
    for l in raw.splitlines():
        p=l.split()
        if len(p)<10 or ":" not in p[4] or not p[9].isdigit() or p[9] not in owned:continue
        try:tx,rx=(int(x,16) for x in p[4].split(":"))
        except ValueError:continue
        rows[p[9]]=dict(tx=tx,rx=rx,local=p[1])
    return dict(fds=fdmap,owned=rows,route=route.strip())
def persist(d,out):
    (d/"h3286-actual-verdict.json").write_text(json.dumps(out,indent=2)+"\n")
    print("H3286_ACTUAL",json.dumps({k:v for k,v in out.items() if k not in ("snapshots","events","logs")}),flush=True)
    assert out["qualification"]

def linux(d):
    r=load(d/"receipt.json")
    cycle=r["cycles"][0]
    p=pause_gate(r.get("h3286_reverse_pause",{}),cycle["gate_ns"])
    after=int(p["end_s"])+2
    progress={k:dict(positive=sum(x>0 for x in v),max_zero=maxzero(v),post_pause_positive=sum(x>0 for x in v[max(0,after):]),last20=sum(x>0 for x in v[-20:])) for k,v in r["load_progress"].items()}
    stop=r["stop"]
    guard=dict(business=r["qualification"],actual_health=load(d/"h3285-health-verdict.json")["actual_direction_count"]==2,actual_reverse_pause=p["pass_actual"],loaded_after_pause=all(v["post_pause_positive"]>=50 and v["last20"]>=17 for v in progress.values()),owned_stop=stop=={"client":0,"server":0})
    persist(d,dict(guards=guard,qualification=all(guard.values()),pause=p,progress=progress,tcp_mbps=cycle["tcp_mbps"],udp=cycle["udp"],ping=cycle["ping"],stop=stop))

def android(d,case):
    mixed=d/"h3246-up";r=load(mixed/"receipt.json")
    assert r["seconds"]==180 and r["direction"]=="up"
    seconds=r["seconds"]
    sel=load(d/"h3261-selector.json")
    c=read(d/"android-root-client.log");s=read(d/"linux-server.log")
    payload=r["origin"];bins=[sum(x["bins"][i] for x in payload["tcp"]) for i in range(seconds)]
    loaded=load(mixed/"h3285-health-events.json")
    cpu=load(mixed/"cpu.json");gate=payload["gate_monotonic_ns"]
    samples=[x for x in cpu if "server_ticks" in x and gate<=x["ns"]<=gate+seconds*1_000_000_000]
    snapshots=[dict(t=(x["ns"]-gate)/1e9,**raw_snapshot(x["android_kernel_raw_snapshot"])) for x in cpu if "android_kernel_raw_snapshot" in x]
    elapsed=(samples[-1]["ns"]-samples[0]["ns"])/1e9 if len(samples)>1 else 0
    cpu_cores={role:(samples[-1][field]-samples[0][field])/100/elapsed for role,field in (("server","server_ticks"),("client","client_ticks"))} if elapsed>0 else {}
    game=case.startswith("game")
    lane_count=int(case[4]) if game else 1
    carrier="game"+str(lane_count) if game else "normal"
    health=load(mixed/"h3285-health-verdict.json")
    guard=dict(exact_business=r["tcp_exact"] and r["short_exact"]==8 and r["udp_sent"]>=.95*seconds*50 and r["udp_app_received"]>0 and r["ping"]["sent"]>=seconds-5 and r["ping"]["received"]>0,
      sustained_delivery=maxzero(bins)<8 and sum(x>0 for x in bins[-20:])>=17 and sum(x>0 for x in bins[-3:])>=2,
      actual_health=health["actual_direction_count"]==2,
      default_selector=sel["arm"]=="default" and sel["client"]=={} and sel["server_launch"]=={},
      actual_backends=bool(re.search(r"WBD_CLIENT_QOS_APPLIED server=false [^\n]*carrier="+carrier+r" backend=raw",c)) and bool(re.search(r"WBD_CLIENT_QOS_APPLIED server=true [^\n]*carrier="+carrier+r" backend=l4",s)),
      no_false_retire=not any(z in c+s for z in ("H3285_HEALTH_TERMINAL", "authenticated-rust-normal-health90")),
      actual_samples=len(samples)>=145 and len(snapshots)>=30 and all(z["owned"] for z in snapshots))
    if game:
        fec="fixed profile=6" if "fixed" in case else "off profile=0"
        guard["actual_fec"]=all(f"V4_PUBLIC_GAME_FEC_APPLIED role={role} lanes={lane_count} mode={fec}" in log for role,log in (("client",c),("server",s)))
        ids=set(re.findall(r"V4_PUBLIC_GAME_GROUP_LANE_READY role=client group_generation=\d+ lane=(\d+)",c))
        guard["all_authenticated_lanes"]=ids==set(map(str,range(1,lane_count+1)))
        guard["owned_stop"]=f"V4_PUBLIC_GAME_NATIVE_STOP_DRAINED role=client lanes={lane_count}" in c and bool(re.search(r"V4_PUBLIC_GAME_GROUP_STOP_DRAINED reason=\S+ remaining_flows=0",s))
        if "fixed" in case:
            matches=[re.search(r"V4_PUBLIC_GAME_FEC_COUNTERS role="+role+r" lanes="+str(lane_count)+r" source_offered=(\d+) parity_offered=(\d+) parity_copied=(\d+)",log) for role,log in (("client",c),("server",s))]
            guard["actual_fec_copied"]=all(m and 0<int(m[3])<=int(m[2]) and int(m[1])>0 for m in matches)
    else:
        p=pause_gate(load(mixed/"h3286-reverse-pause.json"),gate)
        guard["actual_reverse_pause"]=p["pass_actual"]
        guard["owned_stop"]="V4_PUBLIC_NATIVE_STOP_DRAINED role=client" in c and "V4_PUBLIC_MIXED_NORMAL_STOP_DRAINED" in s
    event_rows=[dict(t=e.get("t"),role=e["role"],line=e["line"],fields=kv(e["line"])) for e in loaded if "H3286_" in e["line"] or "H3285_RAW_STALL_" in e["line"]]
    proofs=[];stop_rows=[];state="not_applicable"
    if game:
        role="android-root-client.log"
        detected=[e for e in event_rows if e["role"]==role and "H3285_RAW_STALL_DETECTED " in e["line"]]
        replacements=[e for e in event_rows if e["role"]==role and "H3286_GAME_RAW_STALL_RECOVERY " in e["line"] and e["fields"].get("result")=="reopened"]
        copies=[e for e in event_rows if e["role"]==role and "H3285_RAW_STALL_RECOVERY_COPY " in e["line"]]
        def num(v):
            m=re.search(r"-?\d+",str(v));return int(m[0]) if m else -1
        loaded_replacements=[e for e in replacements if e["t"] is not None and 0<=e["t"]<=seconds]
        for e in loaded_replacements:
            f=e["fields"];t=e["t"];lane=num(f.get("lane"));old=f.get("old_fd");new=f.get("new_fd")
            valid=1<=lane<=lane_count and old!=new and f.get("old_fence")=="drained" and num(f.get("new_outq"))==0 and num(f.get("old_sndbuf"))>0 and num(f.get("old_sndbuf"))==num(f.get("new_sndbuf")) and num(f.get("old_outq"))*10>=num(f.get("old_sndbuf"))*9 and num(f.get("route_mtu"))>0
            d0=[x for x in detected if x["t"] is not None and 0<=t-x["t"]<=8 and x["fields"].get("fd")==old and x["fields"].get("generation")==f.get("generation") and num(x["fields"].get("samples"))>=5 and num(x["fields"].get("age_ms"))>=2000 and re.search(r"poll_writable:\s*false",x["line"]) and re.search(r"poll_error:\s*false",x["line"])]
            c0=[x for x in copies if x["t"] is not None and -1<=x["t"]-t<=8 and x["fields"].get("fd")==new and x["fields"].get("generation")==f.get("generation") and num(x["fields"].get("copied"))>0]
            transitions=[]
            for a in snapshots:
                if not t-10<=a["t"]<=t+1:continue
                oi=a["fds"].get(old)
                if not oi or oi not in a["owned"] or a["owned"][oi]["tx"]<=0:continue
                for b in snapshots:
                    if not t-1<=b["t"]<=t+10 or b["t"]<=a["t"]:continue
                    ni=b["fds"].get(new)
                    if ni and ni in b["owned"] and oi!=ni and oi not in b["owned"]:
                        transitions.append(dict(before=a,after=b,old_inode=oi,new_inode=ni,unchanged_inodes=sorted(set(a["owned"])&set(b["owned"]))))
            sibling={}
            # Existing low-frequency actual control receipts, not appearance.
            for x in loaded:
                if x.get("t") is None or not t-20<=x["t"]<=t+20:continue
                z=kv(x["line"]);j=num(z.get("lane"))
                if j==lane or not 1<=j<=lane_count:continue
                tx="H3285_HEALTH_TX_COPY " in x["line"] and z.get("retire") not in ("1","true")
                rx="H3285_HEALTH_RX_SEEN " in x["line"] and num(z.get("count"))>0
                if tx or rx:sibling.setdefault(str(j),[]).append(dict(t=x["t"],role=x["role"],kind="tx_copy" if tx else "auth_rx"))
            proofs.append(dict(lane=lane,reopen=e,valid_reopen=bool(valid),detected=d0,actual_copies=c0,inode_transitions=transitions,sibling_actual_control=sibling))
        stop_rows=[kv(l) for l in c.splitlines() if "H3286_GAME_RAW_STALL_RECOVERY_STOP " in l and "role=client" in l]
        guard["lane_stop_consistency"]=set(num(z.get("lane")) for z in stop_rows)==set(range(1,lane_count+1)) and all(0<=num(z.get("reopened"))<=num(z.get("attempts"))<=3 for z in stop_rows) and sum(num(z.get("reopened")) for z in stop_rows)==sum("H3286_GAME_RAW_STALL_RECOVERY " in l and "result=reopened" in l for l in c.splitlines())
        guard["all_loaded_reopens_proved"]=all(q["valid_reopen"] and q["detected"] and q["actual_copies"] for q in proofs)
        # A no-opportunity run is genuine functional evidence, NOT a
        # recovery qualification. Cross-run selection requires >=1 proof.
        state="actual_recovered" if proofs and guard["all_loaded_reopens_proved"] else ("trigger_unproven" if detected or replacements else "not_triggered")
        guard["no_unrecovered_loaded_trigger"]=state!="trigger_unproven"
    out=dict(case=case,recovery_opportunity=bool(proofs),recovery_independent_inode_proof=bool(proofs) and all(q["inode_transitions"] for q in proofs),recovery_sibling_control_observed=bool(proofs) and all(q["sibling_actual_control"] for q in proofs),recovery_state=state,recovery_proofs=proofs,lane_stop=stop_rows,guards=guard,qualification=all(guard.values()),positive=sum(x>0 for x in bins),max_zero=maxzero(bins),last20=sum(x>0 for x in bins[-20:]),tail_udp=sum(n>=(seconds-10)*50 for n in r["app"]["udp"]["seqs"]),cpu_cores=cpu_cores,metrics={k:r[k] for k in ("tcp_mbps","udp_sent","udp_app_received","udp_echo_p99_ms","short_exact","ping")},health=health["directions"],pause=None if game else p,snapshots=snapshots,events=event_rows)
    persist(d,out)
if __name__=="__main__":
    linux(Path(sys.argv[2])) if sys.argv[1]=="linux" else android(Path(sys.argv[2]),sys.argv[3])
