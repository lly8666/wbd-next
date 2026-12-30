"""H3353 sparse Android native RAW short-group repair pairing."""
import json,os,re,sys
from pathlib import Path
from h3354_outerquality_check import quality_snapshot,direction_qdisc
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
    for tag,start,end in (("formal",0,120),("startup",0,15),("steady",15,120)):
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
    p,di,arm=plan.split(":");grade=int(os.environ["H3317_FEC_GRADE"])
    assert p in ("normal-fixed4","normal-auto4","game2-fixed4","game4-fixed4") and di=="up" and arm in ("A","B") and grade in (4,5,6)
    d=root/f"{p}-{di}-{arm}";w=d/"h3246-up"
    whole=json.loads((root/"result.json").read_text());full=whole["direct_cli_business"][d.name]
    c=(d/"android-root-client.log").read_text(errors="replace");s=(d/"linux-server.log").read_text(errors="replace")
    carrier=p.split("-")[0];lanes=0 if carrier=="normal" else int(carrier[-1])
    assert f"WBD_CLIENT_QOS_APPLIED server=false priority=2 small=false carrier={carrier} backend=raw" in c
    assert f"WBD_CLIENT_QOS_APPLIED server=true priority=2 small=false carrier={carrier} backend=l4" in s
    assert "WBD_M0_TCP_PROBE_COST" not in c+s
    sel=json.loads((d/"h3261-selector.json").read_text())
    enabled=int(arm=="B" and p!="normal-auto4")
    expected={"WBD_H3342_GAME_AUDIT":"1"} if lanes else {}
    if arm=="A":expected["WBD_H3342_GAME_SHORT_REPAIR" if lanes else "WBD_H3341_SHORT_REPAIR"]="0"
    assert sel["client"]==sel["server_launch"]==sel["server_actual"]==expected,sel
    assert full["profile"]==p and full["configured_fec"]==("auto" if p=="normal-auto4" else f"fixed{grade}") and full["stop"]["owned_tuns_removed"] and full["stop"]["android"]["joined_reader"] and full["stop"]["linux"]["joined_reader"],full
    fec=full["observed_fec"]
    marker="H3342_GAME_SHORT_REPAIR" if lanes else "H3341_SHORT_REPAIR"
    evidence={}
    for side,role,log in (("android","client",c),("linux","server",s)):
        starts=records(log,marker+"_START ");stops=records(log,marker+"_STOP ")
        assert starts and all(r["enabled"]==enabled and (p=="normal-auto4" or r["profile"]==grade) for r in starts),(side,starts)
        assert stops,(side,marker)
        if lanes:assert all(r["lanes"]==lanes for r in starts+stops),(side,starts,stops)
        if not enabled:assert all(r["planned"]==r["copied"]==0 for r in stops),stops
        else:assert sum(r["planned"] for r in stops)>0,stops
        assert all(0<=r["copied"]<=r["planned"] for r in stops),stops
        outer=[line for line in log.splitlines() if ("V4_PUBLIC_GAME_OUTER role="+role in line or "V4_PUBLIC_M2_OUTER role="+role in line)]
        assert any("repair_enabled=0" in line for line in outer),(side,outer)
        assert all("outer_data_retransmitted=" not in line or "outer_data_retransmitted=0" in line for line in outer),outer
        entry=dict(start=starts,stop=stops,outer=outer,
            base_markers=[line for line in log.splitlines() if any(k in line for k in ("H3317_GAME_FEC_ROWS_STOP","H3317_GAME_FEC_CLASS_STOP","WBD_H3066","H3344","V4_PUBLIC_FEC2","V4_PUBLIC_GAME_FEC","V4_PUBLIC_GAME4_COPY_SCHEDULE","M0_GAME_M4_COPY_ABANDON_REASONS"))])
        if lanes:
            assert all(r["physical_planned"]==r["planned"]*lanes and r["expired"]==r["planned"]-r["copied"] for r in stops),stops
            audit=records(log,"H3342_GAME_M4_STOP ");assert audit,(side,audit)
            physical=[sum(r["repair_lane"+str(i)] for r in audit) for i in range(lanes)]
            source=[sum(r["source_lane"+str(i)] for r in audit) for i in range(lanes)]
            extra=[sum(r["lane"+str(i)] for r in stops) for i in range(lanes)]
            assert all(0<=x<=a for x,a in zip(extra,physical)),(side,extra,physical)
            assert sum(extra)==sum(r["physical_copied"] for r in stops),(side,extra,stops)
            entry.update(audit=audit,source_by_lane=source,repair_total_by_lane=physical,repair_extra_by_lane=extra,repair_base_by_lane=[a-x for a,x in zip(physical,extra)])
        else:
            base=records(log,"WBD_H3066_FIXED_REPAIR_STOP ")
            assert base,(side,entry)
            entry["normal_base_repair"]=base
        evidence[side]=entry
    m=json.loads((w/"receipt.json").read_text());assert m["seconds"]==120 and m["voice"]["sent"]==6000 and m["voice"]["offer_qualified"]
    wire=json.loads((w/"formal-wire.json").read_text());cpu=clocks(json.loads((w/"cpu.json").read_text()),wire)
    formal_outer={}
    if wire.get("begin") and wire.get("end"):
        for dev,a in wire["begin"]["wire"].items():
            b=wire["end"]["wire"][dev];formal_outer[dev]=delta(a["counter"],b["counter"])
            formal_outer[dev]["span_s"]=(b["capture_ns"]-a["capture_ns"])/1e9
    outer={};active=json.loads((w/"netem-active.json").read_text());final=json.loads((w/"netem-final.json").read_text())
    for dev in final:
        a=next(x for x in active[dev] if x.get("handle")=="10:");b=next(x for x in final[dev] if x.get("handle")=="10:")
        row=delta(a,b);den=row["packets"]+row["drops"];row["drop_pct"]=100*row["drops"]/den if den else None;outer[dev]=row
    quality=quality_snapshot(c,os.environ["H3354_GE_DIRECTION"])
    qdisc=direction_qdisc({"up":outer["m0droids0"],"down":outer["m0droidtap0"]},os.environ["H3354_GE_DIRECTION"])
    return dict(quality=quality,qdisc=qdisc,actual_quality_pass=quality["qualifies"] and qdisc["qualified"],profile=p,grade=grade,arm=arm,direction=di,source=whole.get("source_sha"),stop=full["stop"],voice=m["voice"],cpu=cpu,formal_outer=formal_outer,netem_lifetime=outer,configured_fec=full["configured_fec"],observed_fec=fec,selector=sel,evidence=evidence)
if __name__=="__main__":
    root=Path(sys.argv[1]);out=[];errors=[]
    for plan in os.environ["H3261_PLAN"].split(","):
        try:out.append(summarize(root,plan))
        except Exception as e:
            errors.append(dict(plan=plan,error=repr(e)))
            print("H3354_ANDROID_OUTER_QUALITY_OBSERVER_ERROR",plan,repr(e),flush=True)
            # A late original harness receipt failure must not hide a completed
            # real application or authenticated quality stream. Preserve raw
            # numeric events and directional qdisc, but NEVER qualify this scope.
            p,di,arm=plan.split(":");d=root/f"{p}-{di}-{arm}";w=d/"h3246-up"
            try:
                c=(d/"android-root-client.log").read_text(errors="replace")
                m=json.loads((w/"receipt.json").read_text())
                active=json.loads((w/"netem-active.json").read_text());final=json.loads((w/"netem-final.json").read_text())
                deltas={dev:delta(next(x for x in active[dev] if x.get("handle")=="10:"),next(x for x in final[dev] if x.get("handle")=="10:")) for dev in final}
                partial=dict(profile=p,arm=arm,direction=di,actual_scope=False,scope_error=repr(e),voice=m["voice"],
                    quality=quality_snapshot(c,os.environ["H3354_GE_DIRECTION"]),
                    qdisc=direction_qdisc({"up":deltas["m0droids0"],"down":deltas["m0droidtap0"]},os.environ["H3354_GE_DIRECTION"]))
                print("H3354_ANDROID_OUTER_QUALITY_PARTIAL "+json.dumps(partial),flush=True)
            except Exception as missing:
                print("H3354_ANDROID_OUTER_QUALITY_PARTIAL_UNAVAILABLE",repr(missing),flush=True)
    result=dict(rows=out,errors=errors,pair_offer_qualified=len(out)==1 and all(r["voice"]["sent"]==6000 for r in out))
    (root/"h3354-android-quality-verdict.json").write_text(json.dumps(result))
    for row in out:
        print("H3354_ANDROID_OUTER_QUALITY_ACTUAL "+json.dumps(row),flush=True)
    sys.exit(1 if errors or len(out)!=1 or not all(r["actual_quality_pass"] for r in out) else 0)
