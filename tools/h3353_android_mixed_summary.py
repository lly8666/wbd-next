"""H3353 exact Android native RAW eight-flow short-repair A/B on GE20."""
import json,os,re,sys
from pathlib import Path
from statistics import median
def records(log,marker):
    rows=[]
    for l in log.splitlines():
        if marker not in l:continue
        body=l.split(marker,1)[1];row={}
        for k,v in re.findall(r"([A-Za-z_][A-Za-z_0-9]*)=(\[[^\]]*\]|[^\s]+)",body):
            if v.startswith("["):
                try:v=json.loads(v)
                except ValueError:pass
            elif v.isdecimal():v=int(v)
            row[k]=v
        if row:rows.append(row)
    return rows
def delta(a,b):return {k:b[k]-a[k] for k in a if k in b and isinstance(a[k],int) and isinstance(b[k],int)}
def clocks(samples,wire):
    valid=[r for r in samples if "server_ticks" in r and "client_ticks" in r]
    assert len(valid)>=3
    g=wire.get("gate_ns")
    observed={}
    for tag,start,end in (("formal",0,60),("startup",0,15),("steady",15,60)):
        if g is None:continue
        a=min(valid,key=lambda x:abs(x["ns"]-(g+start*10**9)));b=min(valid,key=lambda x:abs(x["ns"]-(g+end*10**9)))
        span=(b["ns"]-a["ns"])/1e9
        gd=float(b["guest_uptime"].split()[0])-float(a["guest_uptime"].split()[0])
        # Android CLK_TCK readback if supported; otherwise independently estimate
        # USER_HZ using actual guest uptime/aggregate per-core tick deltas.
        per=[]
        for k in a["guest_cores"]:
            if k in b["guest_cores"] and gd>0:per.append(sum(y-x for x,y in zip(a["guest_cores"][k],b["guest_cores"][k]))/gd)
        gh=wire.get("guest_clk_tck");scope="guest getconf CLK_TCK"
        inferred=median(per) if per else None
        if gh is None:
            gh=100 if inferred is not None and 90<=inferred<=110 else None;scope="inferred from guest uptime/core tick ratios (raw ticks retained)"
        observed[tag]=dict(start_offset_s=(a["ns"]-g)/1e9,end_offset_s=(b["ns"]-g)/1e9,span_s=span,client_ticks=b["client_ticks"]-a["client_ticks"],server_ticks=b["server_ticks"]-a["server_ticks"],host_hz=os.sysconf("SC_CLK_TCK"),guest_hz=gh,guest_hz_scope=scope,guest_user_hz_observed=inferred,client_cpu_s=(b["client_ticks"]-a["client_ticks"])/gh if gh else None,server_cpu_s=(b["server_ticks"]-a["server_ticks"])/os.sysconf("SC_CLK_TCK"),owned_emulator_cpu_s=(b["owned_emulator_ticks"]-a["owned_emulator_ticks"])/os.sysconf("SC_CLK_TCK") if "owned_emulator_ticks" in a and "owned_emulator_ticks" in b and a.get("owned_emulator_pid")==b.get("owned_emulator_pid") else None,qualified_boundary=(abs((a["ns"]-g)/1e9-start)<=2 and abs((b["ns"]-g)/1e9-end)<=2 and span>0))
    core={}
    for k in ("host_cores","guest_cores"):
        peaks={}
        for a,b in zip(valid,valid[1:]):
            for n,x in b[k].items():
                if n not in a[k]:continue
                d=[y-z for y,z in zip(x,a[k][n])];tot=sum(d)
                if tot>0:peaks[n]=max(peaks.get(n,0),100*(tot-d[3]-d[4])/tot)
        core[k]=peaks
    return dict(scope="one actual host timestamp per requested second; guest adb read duration retained; origin gate-relative, app start independently observed; no cross-clock one-way claim",samples=len(valid),errors=[r for r in samples if "error" in r],periods=observed,core_peak=core)
def summarize(root,plan):
    p,di,arm=plan.split(":")
    assert p in ("normal4","normal-fixed4","normal-auto4","game2-off4","game2-fixed4","game4-off4","game4-fixed4") and di in ("up","down") and arm in ("A","B")
    d=root/f"{p}-{di}-{arm}";w=d/("h3246-"+di)
    whole=json.loads((root/"result.json").read_text());full=whole["direct_cli_business"][d.name]
    c=(d/"android-root-client.log").read_text(errors="replace");s=(d/"linux-server.log").read_text(errors="replace")
    carrier=p.split("-")[0].removesuffix("4") if p.startswith("normal") else p.split("-")[0]
    assert f"WBD_CLIENT_QOS_APPLIED server=false priority=2 small=false carrier={carrier} backend=raw" in c
    assert f"WBD_CLIENT_QOS_APPLIED server=true priority=2 small=false carrier={carrier} backend=l4" in s
    assert "WBD_M0_TCP_PROBE_COST" not in c+s
    sel=json.loads((d/"h3261-selector.json").read_text())
    enabled=int(arm=="B")
    expected={"WBD_H3338_GAME4_FIRST_DATA":"0","WBD_H3342_GAME_AUDIT":"1"}
    if arm=="A":expected.update(WBD_H3341_SHORT_REPAIR="0",WBD_H3342_GAME_SHORT_REPAIR="0")
    assert sel["client"]==sel["server_launch"]==sel["server_actual"]==expected,sel
    grade="fixed6"
    assert full["profile"]==p and full["configured_fec"]==grade and full["android_outer_repair"]=="on" and full["stop"]["owned_tuns_removed"] and full["stop"]["android"]["joined_reader"] and full["stop"]["linux"]["joined_reader"],full
    starts=records(c,"H3352_CLIENT_READY_RR_START ");stops=records(c,"H3352_CLIENT_READY_RR_STOP ")
    assert starts and stops and all(r["enabled"]==1 for r in starts+stops),(starts,stops)
    ss=records(s,"H3352_NATIVE_READY_RR_START ");se=records(s,"H3352_NATIVE_READY_RR_STOP ")
    assert ss and se and all(r.get("role")=="server" and r["normal_enabled"]==1 for r in ss+se),(ss,se)
    fec={}
    for role,log in (("client",c),("server",s)):
        # This audit distinguishes optional physical copies from mandatory
        # independently computed base rows. Optional expiry is not a base miss.
        if carrier=="normal":
            st=records(log,"H3341_SHORT_REPAIR_START ");sp=records(log,"H3341_SHORT_REPAIR_STOP ")
            base=records(log,"WBD_H3066_FIXED_REPAIR_STOP ")
            hist=records(log,"H3344_NORMAL_FEC_CLASS_STOP ")
            assert st and sp and base and hist and all(x["enabled"]==enabled for x in st),(role,st,sp,base,hist)
            for x in sp:
                assert x["planned"]==x["copied"]+x["expired"]+x["not_sent"]+x["uncertain"]+x["pending"] and x["pending"]==0 and x["copied"]<=x["cached"]<=x["planned"],x
                if not enabled:assert x["planned"]==0,x
            fec[role]=dict(short_starts=st,short_stops=sp,base_math_and_m4=base,closed_class_hist=hist,physical_scope="Normal base driver_copied excludes optional repeat rows")
        else:
            lanes=int(carrier[-1])
            st=records(log,"H3342_GAME_SHORT_REPAIR_START ");sp=records(log,"H3342_GAME_SHORT_REPAIR_STOP ")
            base=records(log,"H3317_GAME_FEC_ROWS_STOP ")
            physical=records(log,"H3342_GAME_M4_STOP ")
            assert st and sp and base and physical and all(x["enabled"]==enabled and x["lanes"]==lanes and x["profile"]==6 for x in st),(role,st,sp,base,physical)
            for x in sp:
                assert x["planned"]==x["copied"]+x["expired"] and x["copied"]<=x["offered"]<=x["cached"]<=x["planned"] and x["physical_planned"]==lanes*x["planned"] and x["physical_copied"]==sum(x["lane"+str(i)] for i in range(4)) and x["physical_copied"]<=x["physical_planned"],x
                if not enabled:assert x["planned"]==0,x
            base_lanes=[]
            for k in range(lanes):
                all_copied=sum(x["repair_lane"+str(k)] for x in physical)
                extra=sum(x["lane"+str(k)] for x in sp)
                assert all_copied>=extra,(role,k,all_copied,extra)
                base_lanes.append(all_copied-extra)
            fec[role]=dict(short_starts=st,short_stops=sp,base_math_and_first_m4=base,all_physical=physical,base_actual_repair_per_lane=base_lanes,physical_scope="positive M4 physical repair per lane, subtract actual optional repeat lane counts")
    # Mixed retains standard outer-repair ON; check server as well as the
    # previously checked client readback from the direct CLI fixture.
    for role,log in (("client",c),("server",s)):
        marker=(rf"V4_PUBLIC_GAME_OUTER role={role} [^\n]*repair_enabled=1\b" if carrier!="normal" else rf"V4_PUBLIC_M2_OUTER role={role} [^\n]*repair_enabled=1\b")
        assert re.search(marker,log),(role,"missing outer-repair ON")
    m=json.loads((w/"receipt.json").read_text());assert m["tcp_exact"] and m["seconds"]==60 and len(m["app"]["tcp"])==len(m["origin"]["tcp"])==8
    tx,rx=(m["app"]["tcp"],m["origin"]["tcp"]) if di=="up" else (m["origin"]["tcp"],m["app"]["tcp"])
    for i,(a,b) in enumerate(zip(tx,rx)):
        assert a["flow"]==b["flow"]==i and len(a["bins"])==len(b["bins"])==60 and sum(a["bins"])+a["after_cutoff_tx_bytes"]==a["bytes"]==b["bytes"]>0 and sum(b["bins"])<=b["bytes"] and a["sha256"]==b["sha256"] and a["eof"] and b["eof"],(a,b)
    target=8*float(os.environ["H3338_APP_FLOW_MBPS"]);assert target==m["target_mbps"]==0
    flows=[]
    for a,b in zip(tx,rx):
        flows.append(dict(flow=a["flow"],sha256=a["sha256"],accepted_bins=a["bins"],received_bins=b["bins"],accepted_formal_bytes=sum(a["bins"]),accepted_after_cutoff_bytes=a["after_cutoff_tx_bytes"],formal_received_bytes=sum(b["bins"]),tail_bytes=b["bytes"]-sum(b["bins"]),zero_seconds=sum(n==0 for n in b["bins"]),exact_sha_eof=True))
    periods={}
    for label,x,y in (("startup",0,15),("steady",15,60),("formal",0,60)):
        periods[label]=dict(accepted_mbps=8*sum(sum(f["accepted_bins"][x:y]) for f in flows)/(y-x)/1e6,delivered_mbps=8*sum(sum(f["received_bins"][x:y]) for f in flows)/(y-x)/1e6)
    per=[f["formal_received_bytes"] for f in flows]
    jain=sum(per)**2/(8*sum(x*x for x in per)) if sum(per)>0 else None
    wire=json.loads((w/"formal-wire.json").read_text());cpu=clocks(json.loads((w/"cpu.json").read_text()),wire)
    formal_outer={}
    if wire.get("begin") and wire.get("end"):
        for dev,a in wire["begin"]["wire"].items():
            b=wire["end"]["wire"][dev];formal_outer[dev]=delta(a["counter"],b["counter"])
            formal_outer[dev]["span_s"]=(b["capture_ns"]-a["capture_ns"])/1e9
        bytes_outer=sum(x["bytes"] for x in formal_outer.values());packets=sum(x["packets"] for x in formal_outer.values())
        f=cpu["periods"].get("formal",{});qualified=f.get("qualified_boundary") and all(58<=x["span_s"]<=62 and x["drops"]==0 for x in formal_outer.values()) and bytes_outer>0 and packets>0 and f.get("client_cpu_s") is not None
        cpu["formal_wire_cost"]=dict(qualified=bool(qualified),wire_scope="both direction exact outer TCP443 on fixture owned veth/TAP egress before qdisc; skb bytes, not driver TX or peer delivery",outer_bytes=bytes_outer,packets=packets,cpu_seconds_per_GiB={k:f.get(k+"_cpu_s")/(bytes_outer/2**30) if qualified else None for k in ("client","server")},cpu_seconds_per_Mpacket={k:f.get(k+"_cpu_s")/(packets/1e6) if qualified else None for k in ("client","server")})
        cpu["formal_wire_cost"]["combined_cpu_seconds_per_GiB"]=(f["client_cpu_s"]+f["server_cpu_s"])/(bytes_outer/2**30) if qualified else None
    else:cpu["formal_wire_cost"]=dict(qualified=False,error=wire.get("wire_error","missing actual formal boundary"))
    outer={};active=json.loads((w/"netem-active.json").read_text());final=json.loads((w/"netem-final.json").read_text())
    for dev in final:
        a=next((x for x in active[dev] if x.get("handle")=="10:"),None);b=next((x for x in final[dev] if x.get("handle")=="10:"),None)
        if a is None or b is None:continue
        row=delta(a,b);den=row["packets"]+row["drops"];row["drop_pct"]=100*row["drops"]/den if den else None;outer[dev]=row
    return dict(profile=p,arm=arm,direction=di,source=whole.get("source"),business_exact=True,stop=full["stop"],target_mbps=target,offer_qualified=(.95*target<=periods["formal"]["accepted_mbps"]<=1.05*target) if target else None,periods=periods,flows=flows,voice=m["voice"],bulk=m["bulk"],ping=m["ping"],cpu=cpu,formal_outer=formal_outer,netem_lifetime=outer,configured_fec=full["configured_fec"],observed_fec=full.get("observed_fec"),short_repair=fec,client_fec_markers=[x for x in c.splitlines() if "FEC_APPLIED" in x or "FEC_ROWS_STOP" in x or "FEC_CLASS_STOP" in x],server_fec_markers=[x for x in s.splitlines() if "FEC_APPLIED" in x or "FEC_ROWS_STOP" in x or "FEC_CLASS_STOP" in x],selector=sel,client_start=starts,client_stop=stops,server_start=ss,server_stop=se,flow_jain=jain,gui_network=json.loads((d/"physical-network-current.json").read_text()),host_guest_network_before=json.loads((w/"network-before.json").read_text()),host_guest_network_after=json.loads((w/"network-after.json").read_text()))
if __name__=="__main__":
    root=Path(sys.argv[1]);out=[];errors=[]
    for plan in os.environ["H3261_PLAN"].split(","):
        try:out.append(summarize(root,plan))
        except Exception as e:errors.append(dict(plan=plan,error=repr(e)));print("H3353_ANDROID_MIXED_OBSERVER_ERROR",plan,repr(e),flush=True)
    offers=[r["periods"]["formal"]["accepted_mbps"] for r in out]
    result=dict(rows=out,errors=errors,pair_offer_qualified=(len(out)==2 and all(x["offer_qualified"] for x in out) and min(offers)>=.95*max(offers)) if out and out[0]["target_mbps"] else None)
    (root/"h3353-android-mixed-verdict.json").write_text(json.dumps(result))
    for row in out:
        print("H3353_ANDROID_MIXED_AUDIT "+json.dumps({k:v for k,v in row.items() if k in ("arm","profile","direction","flow_jain","periods","cpu","netem_lifetime","client_start","client_stop","server_start","server_stop","voice","bulk","ping","flows","short_repair","formal_outer","selector")}),flush=True)
    sys.exit(1 if errors else 0)
