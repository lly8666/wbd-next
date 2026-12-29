"""H3338 exact Android Game4 F6 native first-DATA audit; independent raw/ledger/quality evidence."""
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
    for tag,start,end in (("formal",0,90),("startup",0,30),("steady",30,90)):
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
def fec(text,role):
    rr=[x for x in records(text,"H3317_GAME_FEC_ROWS_STOP ") if x.get("role")==role]
    cc=[x for x in records(text,"H3317_GAME_FEC_CLASS_STOP ") if x.get("role")==role]
    assert rr and cc,(role,"missing exact row and class logs")
    for r in rr:
        assert r["sent"]==r["copied"]<=r["offered"]<=r["generated"]<=r["planned"],r
        sub=[x for x in cc if x.get("group")==r.get("group")]
        assert len(sub)==3 and sum(x["r_planned"] for x in sub)==r["planned"] and sum(x["r_sent"] for x in sub)==r["sent"],(r,sub)
    for x in cc:
        h=x["k_hist"];assert len(h)==17 and sum(h)==x["closed"]==x["full"]+x["partial"] and h[16]==x["full"],x
        x["configured_plan"]=sum(n*min(20,(k*20+15)//16) for k,n in enumerate(h))
        assert x["configured_plan"]==x["r_planned"],x
    plan=sum(x["configured_plan"] for x in cc);assert plan==sum(x["planned"] for x in rr)
    generated=sum(x["generated"] for x in rr);copied=sum(x["copied"] for x in rr)
    phys=records(text,"H3332_GAME_PHYSICAL_STOP ")
    assert len(phys)==4 and len({x["lane"] for x in phys})==4,phys
    for x in phys:
        for i in range(3):
            assert x["scheduled"][i]==sum(x[k][i] for k in ("m4_positive","m4_negative","dispatch_drop","deadline_expired","capacity_evicted","stop_future","stop_due","stop_expired","stop_unknown")),x
            assert x["staged"][i]==x["m4_positive"][i]+x["m4_negative"][i],x
        assert x["stop_unknown"]==[0,0,0],x
    actual=sum(x["m4_positive"][2] for x in phys)
    return dict(plan=plan,math=generated,first_m4=copied,math_pct=100*generated/plan if plan else None,first_m4_pct=100*copied/plan if plan else None,physical_pct=100*actual/(4*plan) if plan else None,per_lane=[dict(lane=x["lane"],configured_pct=100*x["m4_positive"][2]/plan if plan else None,source=x["m4_positive"][1],repair=x["m4_positive"][2]) for x in phys],rows=rr,classes=cc,physical=phys,peer_rx=records(text,"V4_PUBLIC_GAME_FEC_COUNTERS "))
def summarize(root,plan):
    p,di,arm=plan.split(":");assert p=="game4-fixed4" and di=="up" and arm in ("A","B")
    d=root/f"{p}-{di}-{arm}";w=d/"h3246-up"
    whole=json.loads((root/"result.json").read_text());full=whole["direct_cli_business"][d.name]
    c=(d/"android-root-client.log").read_text(errors="replace");s=(d/"linux-server.log").read_text(errors="replace")
    assert "WBD_CLIENT_QOS_APPLIED server=false priority=2 small=false carrier=game4 backend=raw" in c
    assert "WBD_CLIENT_QOS_APPLIED server=true priority=2 small=false carrier=game4 backend=l4" in s
    assert "WBD_M0_TCP_PROBE_COST" not in c+s
    sel=json.loads((d/"h3261-selector.json").read_text());expected={"WBD_H3338_GAME4_FIRST_DATA":str(int(arm=="B")),"WBD_H3332_GAME_PHYSICAL_AUDIT":"1"}
    assert sel["client"]==expected and sel["server_launch"]==sel["server_actual"]=={"WBD_H3338_GAME4_FIRST_DATA":"0","WBD_H3332_GAME_PHYSICAL_AUDIT":"1"},sel
    assert full["profile"]==p and full["configured_fec"]=="fixed6" and full["stop"]["owned_tuns_removed"] and full["stop"]["android"]["joined_reader"] and full["stop"]["linux"]["joined_reader"],full
    for role,log in (("client",c),("server",s)):
        assert f"V4_PUBLIC_GAME_FEC_APPLIED role={role} lanes=4 mode=fixed profile=6" in log
    starts=records(c,"H3338_GAME4_FIRST_START ");stops=records(c,"H3338_GAME4_FIRST_STOP ")
    assert starts and all(r["enabled"]==int(arm=="B") for r in starts),starts
    assert stops and all(r["enabled"]==int(arm=="B") for r in stops),stops
    attach=records(c,"H3338_GAME4_FIRST_ATTACH ")
    assert "H3338_FIRST_DATA_MISSING_SCOPE" not in c+s
    if arm=="B":
        assert attach and all(r.get("enabled")==1 and r.get("unsupported")==0 for r in attach),attach
        assert all(r.get("attach_count",0)>=1 and r.get("unsupported")==0 and r["grant_mtu"]>=r["mtu_generated"] and r["generated"]==r["mtu_generated"]+r["small_generated"] and r["bytes"]==r["mtu_bytes"]+r["small_bytes"] for r in stops),stops
    ss=records(s,"H3338_GAME4_FIRST_START ");se=records(s,"H3338_GAME4_FIRST_STOP ")
    assert ss and se and all(r["enabled"]==0 for r in ss+se),(ss,se)
    m=json.loads((w/"receipt.json").read_text());assert m["tcp_exact"] and m["seconds"]==90 and len(m["app"]["tcp"])==len(m["origin"]["tcp"])==2
    for a,b in zip(m["app"]["tcp"],m["origin"]["tcp"]):
        assert len(a["bins"])==len(b["bins"])==90 and sum(a["bins"])+a["after_cutoff_tx_bytes"]==a["bytes"]==b["bytes"]>0 and sum(b["bins"])<=b["bytes"] and a["sha256"]==b["sha256"] and a["eof"] and b["eof"],(a,b)
    target=2*float(os.environ["H3338_APP_FLOW_MBPS"]);assert m["target_mbps"]==target
    flows=[]
    for a,b in zip(m["app"]["tcp"],m["origin"]["tcp"]):
        flows.append(dict(accepted_bins=a["bins"],received_bins=b["bins"],accepted_formal_bytes=sum(a["bins"]),accepted_after_cutoff_bytes=a["after_cutoff_tx_bytes"],formal_received_bytes=sum(b["bins"]),tail_bytes=b["bytes"]-sum(b["bins"]),exact_sha_eof=True))
    periods={}
    for label,x,y in (("startup",0,30),("steady",30,90),("formal",0,90)):
        periods[label]=dict(accepted_mbps=8*sum(sum(f["accepted_bins"][x:y]) for f in flows)/(y-x)/1e6,delivered_mbps=8*sum(sum(f["received_bins"][x:y]) for f in flows)/(y-x)/1e6)
    wire=json.loads((w/"formal-wire.json").read_text());cpu=clocks(json.loads((w/"cpu.json").read_text()),wire)
    formal_outer={}
    if wire.get("begin") and wire.get("end"):
        for dev,a in wire["begin"]["wire"].items():
            b=wire["end"]["wire"][dev];formal_outer[dev]=delta(a["counter"],b["counter"])
            formal_outer[dev]["span_s"]=(b["capture_ns"]-a["capture_ns"])/1e9
        bytes_outer=sum(x["bytes"] for x in formal_outer.values());packets=sum(x["packets"] for x in formal_outer.values())
        f=cpu["periods"].get("formal",{});qualified=f.get("qualified_boundary") and all(88<=x["span_s"]<=92 and x["drops"]==0 for x in formal_outer.values()) and bytes_outer>0 and packets>0 and f.get("client_cpu_s") is not None
        cpu["formal_wire_cost"]=dict(qualified=bool(qualified),wire_scope="both direction exact outer TCP443 on fixture owned veth/TAP egress before qdisc; skb bytes, not driver TX or peer delivery",outer_bytes=bytes_outer,packets=packets,cpu_seconds_per_GiB={k:f.get(k+"_cpu_s")/(bytes_outer/2**30) if qualified else None for k in ("client","server")},cpu_seconds_per_Mpacket={k:f.get(k+"_cpu_s")/(packets/1e6) if qualified else None for k in ("client","server")})
    else:cpu["formal_wire_cost"]=dict(qualified=False,error=wire.get("wire_error","missing actual formal boundary"))
    outer={};active=json.loads((w/"netem-active.json").read_text());final=json.loads((w/"netem-final.json").read_text())
    for dev in final:
        a=next(x for x in active[dev] if x.get("handle")=="10:");b=next(x for x in final[dev] if x.get("handle")=="10:")
        row=delta(a,b);den=row["packets"]+row["drops"];row["drop_pct"]=100*row["drops"]/den if den else None;outer[dev]=row
    return dict(profile=p,arm=arm,direction=di,source=whole.get("source"),business_exact=True,stop=full["stop"],target_mbps=target,offer_qualified=(.95*target<=periods["formal"]["accepted_mbps"]<=1.05*target) if target else None,periods=periods,flows=flows,voice=m["voice"],bulk=m["bulk"],ping=m["ping"],cpu=cpu,formal_outer=formal_outer,netem_lifetime=outer,client_fec=fec(c,"client"),server_fec=fec(s,"server"),selector=sel,first_start=starts,first_stop=stops,attach=attach,peer_start=ss,peer_stop=se,gui_network=json.loads((d/"physical-network-current.json").read_text()),host_guest_network_before=json.loads((w/"network-before.json").read_text()),host_guest_network_after=json.loads((w/"network-after.json").read_text()))
if __name__=="__main__":
    root=Path(sys.argv[1]);out=[];errors=[]
    for plan in os.environ["H3261_PLAN"].split(","):
        try:out.append(summarize(root,plan))
        except Exception as e:errors.append(dict(plan=plan,error=repr(e)));print("H3338_ANDROID_OBSERVER_ERROR",plan,repr(e),flush=True)
    offers=[r["periods"]["formal"]["accepted_mbps"] for r in out]
    result=dict(rows=out,errors=errors,pair_offer_qualified=(len(out)==2 and all(x["offer_qualified"] for x in out) and min(offers)>=.95*max(offers)) if out and out[0]["target_mbps"] else None)
    (root/"h3338-android-verdict.json").write_text(json.dumps(result))
    for row in out:
        print("H3338_ANDROID_AUDIT "+json.dumps({k:v for k,v in row.items() if k in ("arm","target_mbps","offer_qualified","periods","cpu","netem_lifetime")}),flush=True)
    sys.exit(1 if errors else 0)
