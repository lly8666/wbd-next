"""H3317 exact Android sender audit; fixture only, no product knobs."""
import json, os, re, sys
from pathlib import Path

def records(log, marker):
    result=[]
    for line in log.splitlines():
        if marker not in line:
            continue
        body=line.split(marker,1)[1]
        row={}
        for key,value in re.findall(r"([A-Za-z_][A-Za-z0-9_]*)=(\[[^\]]*\]|[^\s]+)",body):
            if value.startswith("["):
                try: value=json.loads(value)
                except ValueError: pass
            elif value.isdecimal(): value=int(value)
            row[key]=value
        if row: result.append(row)
    return result
def summarize(root):
    p,di,arm=os.environ["H3261_PLAN"].split(":")
    assert di=="up" and arm=="default"
    d=root/f"{p}-{di}-{arm}";w=d/"h3246-up"
    whole=json.loads((root/"result.json").read_text())
    full=whole["direct_cli_business"][d.name]
    assert "error" not in full,("fixture actual business not completed",full.get("error"))
    c=(d/"android-root-client.log").read_text(errors="replace");s=(d/"linux-server.log").read_text(errors="replace")
    carrier="normal" if p.startswith("normal") else ("game2" if p.startswith("game2") else "game4")
    assert f"WBD_CLIENT_QOS_APPLIED server=false priority=2 small=false carrier={carrier} backend=raw" in c
    assert f"WBD_CLIENT_QOS_APPLIED server=true priority=2 small=false carrier={carrier} backend=l4" in s
    assert not re.search(r"WBD_M0_TCP_PROBE_COST|WBD_M0_TCP_INFO",c+s)
    sel=json.loads((d/"h3261-selector.json").read_text());assert sel["client"]==sel["server_launch"]==sel["server_actual"]=={}
    net=json.loads((d/"physical-network-current.json").read_text());assert net["network_is_active"]=="true"
    assert full["profile"]==p and full["stop"]["owned_tuns_removed"] and full["stop"]["android"]["joined_reader"] and full["stop"]["linux"]["joined_reader"]
    m=json.loads((w/"receipt.json").read_text())
    assert m["tcp_exact"] and m["seconds"]==40 and len(m["app"]["tcp"])==len(m["origin"]["tcp"])==2
    for a,b in zip(m["app"]["tcp"],m["origin"]["tcp"]):
        assert a["bytes"]==b["bytes"]>0 and a["sha256"]==b["sha256"] and a["eof"] and b["eof"]
    grade=None if p=="normal-auto4" else int(os.environ["H3317_FEC_GRADE"])
    assert grade is None or full["configured_fec"]==f"fixed{grade}",full
    if carrier=="normal":
        readback=full["observed_fec"]
        assert readback["android"]["mode"]==readback["linux"]["mode"]==("auto" if grade is None else "fixed")
        if grade is not None:
            assert all(x["profile"]==grade and not x["pending"] and x["applied"]>0 for x in (readback["android"],readback["linux"]))
    else:
        lanes=2 if carrier=="game2" else 4
        for role,text in (("client",c),("server",s)):
            assert f"V4_PUBLIC_GAME_FEC_APPLIED role={role} lanes={lanes} mode=fixed profile={grade}" in text
    def fec(text,role):
        if carrier!="normal":
            allrows=records(text,"H3317_GAME_FEC_ROWS_STOP ")
            classes=records(text,"H3317_GAME_FEC_CLASS_STOP ")
            assert allrows and classes,(role,"missing final H3317 ledger")
            selected=[x for x in allrows if x.get("role")==role]
            klass=[x for x in classes if x.get("role")==role]
            if not selected and allrows: assert False,(role,allrows)
            assert all(k in x and isinstance(x[k],int) for x in selected for k in ("planned","generated","offered","copied","sent")),selected
            for row in selected:
                assert row["sent"]==row["copied"]<=row["offered"]<=row["generated"]<=row["planned"],row
                sub=[x for x in klass if x.get("group")==row.get("group")]
                assert len(sub)==3,sub
                assert sum(x["r_planned"] for x in sub)==row["planned"] and sum(x["r_sent"] for x in sub)==row["sent"],sub
                for x in sub:
                    assert x["closed"]==x["full"]+x["partial"]==sum(x["k_hist"]) and x["k_hist"][16]==x["full"],x
            names=("planned","generated","offered","copied","sent","source_offered","expired_flights","failed","source_arena_refused","source_owner_refused","source_submit_refused","stop_open_bytes","stop_charged_bytes","stop_queued_jobs","stop_outstanding_jobs","stop_flight_jobs","final_charged_bytes","final_outstanding_jobs")
            sums={k:sum(x[k] for x in selected) if all(isinstance(x.get(k),int) for x in selected) else None for k in names}
            sums.update(copy_pct=100*sums["copied"]/sums["planned"] if sums["planned"] else None,gen_pct=100*sums["generated"]/sums["planned"] if sums["planned"] else None)
            return dict(total=sums,rows=selected,classes=klass,old_rx=records(text,"V4_PUBLIC_GAME_FEC_COUNTERS "))
        rr=records(text,"WBD_H3066_FIXED_REPAIR_STOP ")
        pipes=records(text,"WBD_FEC_MAX_PIPELINE_STOP ")
        assert rr and pipes,(role,"missing Normal final FEC ledger")
        sums={k:sum(x[k] for x in rr) if all(isinstance(x.get(k),int) for x in rr) else None for k in ("planned","generated","driver_copied","expired_pending_jobs","expired_flight_rows","pressure_jobs","stop_flight_rows","stop_queued_jobs")}
        if role=="client": assert sums["driver_copied"]<=sums["generated"]<=sums["planned"],rr
        sums.update(offered=None,copied=sums["driver_copied"],copy_pct=100*sums["driver_copied"]/sums["planned"] if sums["planned"] else None,gen_pct=100*sums["generated"]/sums["planned"] if sums["planned"] else None,source_copied=sum(x["source_copied"] for x in pipes))
        return dict(total=sums,rows=rr,pipelines=pipes,rx=records(text,"H3303_RX_STAGE_STOP "),rx_go=records(text,"V4_PUBLIC_FEC2_RX_PROOF "),generated_note=("synchronous math rows; server helper may additionally generate tail rows" if role=="server" else "actual successful math rows"),helper=records(text,"H3154_FEC "),helper_stop=records(text,"H3154_STOP "))
    cf=fec(c,"client");sf=fec(s,"server")
    active=json.loads((w/"netem-active.json").read_text());final=json.loads((w/"netem-final.json").read_text())
    filt=json.loads((w/"netem-filter-final.json").read_text())
    assert set(active)==set(final)=={"m0droidtap0","m0droids0"}
    outer={}
    clean=os.environ["H3299_GE"]=="0"
    for dev in final:
        before=next(q for q in active[dev] if q.get("handle")=="10:")
        after=next(q for q in final[dev] if q.get("handle")=="10:")
        bypass=next(q for q in final[dev] if q.get("handle")=="20:")
        assert after["kind"]==("pfifo" if clean else "netem") and after["parent"]=="1:1"
        assert after["packets"]>0 and after["overlimits"]==0 and bypass["drops"]==0
        assert after["drops"]==0 if clean else after["drops"]>0
        rule,=[r for r in filt["filters"][dev] if r.get("kind")=="flower" and r.get("options",{}).get("keys")]
        selector=filt["selectors"][dev]
        keys=rule["options"]["keys"]
        assert int(keys[selector["port_key"]])==443 and keys["ip_proto"]=="tcp"
        outer[dev]={k:after[k]-before[k] for k in ("packets","bytes","drops") if k in after and k in before}
    def interface_snapshot(path,key,iface):
        data=json.loads(path.read_text()).get(key,"")
        for block in re.split(r"(?m)(?=^\d+: )",data):
            if not re.match(r"^\d+: "+re.escape(iface)+r"(?:@[^:]+)?: ",block): continue
            out={}
            for kind in ("RX","TX"):
                q=re.search(r"(?m)^\s*"+kind+r":\s+bytes\s+packets[^\n]*\n\s*(\d+)\s+(\d+)",block)
                if q:out[kind.lower()+"_bytes"]=int(q[1]);out[kind.lower()+"_packets"]=int(q[2])
            return out
        return {}
    interface_aggregate={}
    for role,key,iface in (("client","guest_link",net["network_ifname"]),("server","server_link","wan0")):
        before=interface_snapshot(w/"network-before.json",key,iface)
        after=interface_snapshot(w/"network-after.json",key,iface)
        interface_aggregate[role]=dict(iface=iface,**{k:after[k]-before[k] for k in before if k in after and after[k]>=before[k]})
    samples=json.loads((w/"cpu.json").read_text());valid=[x for x in samples if "host_cores" in x and "guest_cores" in x]
    assert len(valid)>=3
    cpu={}
    for k in ("host_cores","guest_cores"):
        pc={}
        for a,b in zip(valid,valid[1:]):
            for core,x in b[k].items():
                if core not in a[k]: continue
                dif=[i-j for i,j in zip(x,a[k][core])]
                total=sum(dif)
                if total<=0 or min(dif)<0: continue
                pc.setdefault(core,[]).append(100*(total-dif[3]-dif[4])/total)
        cpu[k]={core:dict(n=len(v),mean=sum(v)/len(v),max=max(v),ge95=sum(q>=95 for q in v)) for core,v in pc.items()}
    cpu_seconds={"client":m["cpu"]["client_ticks"]/100,"server":m["cpu"]["server_ticks"]/m["cpu"]["host_hz"]}
    total_bytes=sum(x.get("bytes",0) for x in outer.values());total_packets=sum(x.get("packets",0) for x in outer.values())
    units=dict(cpu_seconds=cpu_seconds,business_cpu_s_gib={k:v/(m["tcp_formal_bytes"]/2**30) for k,v in cpu_seconds.items()},observed_outer_cpu_s_gib={k:v/(total_bytes/2**30) if total_bytes else None for k,v in cpu_seconds.items()},observed_outer_cpu_s_mpacket={k:v/(total_packets/1e6) if total_packets else None for k,v in cpu_seconds.items()},
        outer_scope="exact TCP443 tuple tc egress bytes and packets after impairment; not source accepted raw TX; generation lifetime and CPU scope approximate; not L3 exact driver bytes")
    units["interface_aggregate_cpu_s_gib"]={}
    units["interface_aggregate_cpu_s_mpacket"]={}
    for role,counts in interface_aggregate.items():
        b=counts.get("rx_bytes",0)+counts.get("tx_bytes",0)
        p=counts.get("rx_packets",0)+counts.get("tx_packets",0)
        units["interface_aggregate_cpu_s_gib"][role]=cpu_seconds[role]/(b/2**30) if b else None
        units["interface_aggregate_cpu_s_mpacket"][role]=cpu_seconds[role]/(p/1e6) if p else None
    units["interface_scope"]="actual physical guest network and server WAN interface aggregate, includes other traffic and tail; no TUN; CPU sampling window approximate"
    raw=[line for line in c.splitlines() if re.search(r"RAW_STALL|RAW_SEND|RAW_TX|RAW_CREDIT|H3305_RAW_SNDBUF|M4_|WORK_CREDIT|WORK_QUEUE|OUTQ|INGRESS|ELASTIC|FAIR_ADMISSION",line)]
    runtime=dict(partial_samples=sum("H3285_ANDROID_RAW_TX_FAULT" in l and "PartialErrnoUnavailable" in l for l in c.splitlines()),eagain_samples=sum("H3285_ANDROID_RAW_TX_FAULT" in l and "Backpressure" in l for l in c.splitlines()),raw_path=raw)
    def logical(text):
        rows=records(text,"H3299_MIDDLE_TCP_STOP ")
        required=("bytes_sent","bytes_retrans","total_retrans","timeouts","recoveries","dsack_dups")
        if not rows or not all(all(isinstance(q.get(k),int) for k in required) for q in rows):return None
        v={k:sum(q[k] for q in rows) for k in required};first=v["bytes_sent"]-v["bytes_retrans"]
        v.update(first_bytes=first,logical_retry_pct=100*v["bytes_retrans"]/first if first>0 else None)
        return v
    bins=[sum(x["bins"][i] for x in m["origin"]["tcp"]) for i in range(40)]
    quality=bool(m["voice"]["offer_qualified"] and m["bulk"]["offer_qualified"] and "received" in m["ping"])
    return dict(status="VALID",full_quality=quality,profile=p,grade=grade,stress="clean" if clean else "ge20",configured_fec=full["configured_fec"],actual_fec=full["observed_fec"],stop=full["stop"],network=net,selectors=sel,tcp_mbps=m["tcp_mbps"],tcp_exact=m["tcp_exact"],
        tcp_bytes=m["tcp_formal_bytes"],tcp_total=m["tcp_total_bytes"],positive_bins=sum(x>0 for x in bins),first20_mbps=sum(bins[:20])*8/20e6,last20_mbps=sum(bins[20:])*8/20e6,
        voice=m["voice"],bulk=m["bulk"],ping=m["ping"],client_fec=cf,server_fec=sf,peer_parity_scope="Normal authenticated PN accepted counts where exposed; Game unique logical repair receipt NA; old source/recovered candidates are not unique parity",cpu=cpu,cpu_window=m["cpu"],resource_units=units,outer=outer,interface_aggregate=interface_aggregate,
        raw=runtime,wire_receipts={role:[line for line in text.splitlines() if re.search(r"WBD_GAME_FEC_PIPELINE_STOP|V4_PUBLIC_GAME_OUTER|V4_PUBLIC_M2_OUTER|WBD_GAME_FEC_LINUX_NORMAL_OUTER_STOP|WBD_LINUX_RAW_RX_RCVBUF|H3303_RX_STAGE_STOP",line)] for role,text in (("client",c),("server",s))},logical_retry={"client":logical(c),"server":logical(s)},delayed_pair_readback={role:records(text,"H3299_DELAYED_RETRANS_START ") for role,text in (("client",c),("server",s))})
def main():
    root=Path(sys.argv[1])
    try: result=summarize(root)
    except Exception as exc:
        import traceback
        result=dict(status="INVALID",error=repr(exc),trace=traceback.format_exc())
    (root/"h3317-android-verdict.json").write_text(json.dumps(result,indent=2))
    slim={k:v for k,v in result.items() if k not in ("raw","voice","bulk","ping","network","selectors")}
    for k in ("voice","bulk","ping"):
        if isinstance(result.get(k),dict):slim[k]={a:b for a,b in result[k].items() if a not in ("raw","tx_bins","rx_bins")}
    if "raw" in result:slim["raw"]={k:v for k,v in result["raw"].items() if k!="raw_path"}
    print("H3317_ANDROID_AUDIT "+json.dumps(slim),flush=True)
    if result["status"]!="VALID":sys.exit(1)
if __name__=="__main__":main()
