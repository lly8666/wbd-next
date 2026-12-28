"""H3307 exact Android explicit sender pair 0/1, no other selector override."""
import json,os,re,sys
from pathlib import Path
from h3313_fec_group_receipt import FLAG,group_witness
def fields(line):
    return dict(re.findall(r'([A-Za-z_][A-Za-z0-9_]*)=([^\s]+)',line))
def witness(log,role,carrier,enabled):
    # Only mechanical reconstruction of one observed concurrently inserted
    # timestamped Go V4_PUBLIC line inside a Rust receipt, with a complete
    # adjacent continuation and all original fields retained. Raw lines are
    # archived; nothing is guessed or defaulted from the expected selector.
    raw=log.splitlines()
    recon=[]
    def records(marker):
        out=[]
        for i,l in enumerate(raw):
            if marker not in l:continue
            body=l[l.index(marker):]
            inserted=re.search(r"\d{4}/\d\d/\d\d \d\d:\d\d:\d\d V4_PUBLIC_[A-Z0-9_]+(?: [^\r\n]*)",body)
            if inserted:
                j=i+1
                while j<len(raw) and j<=i+64 and re.fullmatch(r"\d{4}/\d\d/\d\d \d\d:\d\d:\d\d V4_PUBLIC_[A-Z0-9_]+(?: [^\r\n]*)",raw[j]):
                    j+=1
                assert j<len(raw) and j<=i+64,(marker,"missing literal continuation",l)
                tail=raw[j]
                assert tail and not re.search(r"(?:\d{4}/\d\d/\d\d \d\d:\d\d:\d\d |H3299_|H3302_|WBD_|V4_PUBLIC_)",tail),(marker,"non-receipt continuation",l,tail)
                rebuilt=body[:inserted.start()]+tail
                if marker.endswith("START "):
                    assert re.fullmatch(r"H3299_DELAYED_RETRANS_START carrier=(normal|game2|game4) role=(client|server) enabled=[01] generation=\d+",rebuilt),rebuilt
                else:
                    assert re.fullmatch(r"H3299_DELAYED_RETRANS_STOP (?:[A-Za-z_][A-Za-z0-9_]*=(?:\d+|true|false) ?)+",rebuilt),rebuilt
                recon.append({"marker":marker,"raw":raw[i:j+1],"reconstructed":rebuilt})
                body=rebuilt
            out.append(fields(body))
        return out
    starts=records("H3299_DELAYED_RETRANS_START ")
    stops=records("H3299_DELAYED_RETRANS_STOP ")
    assert len(starts)==len(stops)==1,(role,starts,stops)
    assert starts[0]["role"]==role and starts[0]["carrier"]==carrier and starts[0]["enabled"]==str(enabled),starts
    stop=stops[0];assert stop["enabled"]==str(bool(enabled)).lower(),stop
    keys=("original_copied","original_copied_inner_bytes","retx_copied","retx_copied_inner_bytes","retained","retained_bytes","scheduled","scheduled_bytes","pending","pending_capacity_bytes","pending_inner_bytes","cap_blocked","cap_blocked_bytes","dispatched","dispatched_inner_bytes","receipts","receipt_inner_bytes","actual_copied","actual_copied_inner_bytes","not_copied","not_copied_inner_bytes","cleared","cleared_bytes","peak","peak_capacity_bytes","min_dispatch_delay_us","max_dispatch_delay_us","sum_dispatch_delay_us","limit_packets","limit_capacity_bytes")
    assert all(k in stop and stop[k].isdigit() for k in keys),stop
    n={k:int(stop[k]) for k in keys}
    assert n["retained"]==n["scheduled"]+n["cap_blocked"] and n["retained_bytes"]==n["scheduled_bytes"]+n["cap_blocked_bytes"],stop
    assert n["scheduled"]==n["dispatched"]+n["cleared"]+n["pending"] and n["scheduled_bytes"]==n["dispatched_inner_bytes"]+n["cleared_bytes"]+n["pending_inner_bytes"],stop
    assert n["receipts"]<=n["dispatched"] and n["receipts"]==n["actual_copied"]+n["not_copied"] and n["receipt_inner_bytes"]==n["actual_copied_inner_bytes"]+n["not_copied_inner_bytes"],stop
    assert n["pending"]==0 and n["limit_packets"]==512 and n["limit_capacity_bytes"]==1048576 and n["peak"]<=512 and n["peak_capacity_bytes"]<=1048576,stop
    if n["dispatched"]:assert 20000<=n["min_dispatch_delay_us"]<=n["max_dispatch_delay_us"] and n["min_dispatch_delay_us"]*n["dispatched"]<=n["sum_dispatch_delay_us"]<=n["max_dispatch_delay_us"]*n["dispatched"],stop
    else:assert not any(n[k] for k in ("min_dispatch_delay_us","max_dispatch_delay_us","sum_dispatch_delay_us")),stop
    for field in ("retained_consistent","scheduled_consistent","receipt_consistent"):assert stop[field]=="true",stop
    assert int(stop["original_copied"])>0,stop
    assert int(stop["receipts"])<=int(stop["dispatched"]),stop
    if enabled and int(stop["dispatched"]):
        assert int(stop["min_dispatch_delay_us"])>=20000,stop
    if not enabled:assert all(int(stop[x])==0 for x in ("retained","scheduled","dispatched","actual_copied")),stop
    middle=[fields(l) for l in log.splitlines() if "H3299_MIDDLE_TCP_STOP " in l]
    pair_tx=[fields(l) for l in log.splitlines() if "H3302_PAIR_TX_STOP " in l]
    pair_rx=[fields(l) for l in log.splitlines() if "H3302_PAIR_RX_STOP " in l]
    if enabled and int(stop["retx_copied"]):assert pair_tx, (role,"missing TX marker witness")
    for t in pair_tx:
        assert t.get("role") in (role,None,"unknown") and int(t["exhausted"])==0
        if not enabled:assert int(t["marked"])==0
    for x in pair_rx:
        assert x.get("role") in (role,None,"unknown") and x["consistent"]=="true" and int(x["invalid"])==int(x["recommit"])==0
        assert int(x["decoded"])==sum(int(x[k]) for k in ("admitted","suppressed","rejected"))
        assert int(x["tracked"])==int(x["expired"])+int(x["live"])
        if not enabled:assert int(x["decoded"])==0
    return dict(start=starts[0],stop=stop,middle=middle,pair_tx=pair_tx,pair_rx=pair_rx,log_reconstruction=recon,
        suppressed=sum(int(x["suppressed"]) for x in pair_rx),decoded=sum(int(x["decoded"]) for x in pair_rx))
def parse(root,profile,direction,arm):
    d=root/f"{profile}-{direction}-{arm}";enabled=int(arm[-1]);carrier="normal" if profile.startswith("normal") else ("game4" if profile.startswith("game4") else "game2")
    client=(d/"android-root-client.log").read_text(errors="replace");server=(d/"linux-server.log").read_text(errors="replace")
    assert f"WBD_CLIENT_QOS_APPLIED server=false priority=2 small=false carrier={carrier} backend=raw" in client
    assert f"WBD_CLIENT_QOS_APPLIED server=true priority=2 small=false carrier={carrier} backend=l4" in server
    assert not re.search(r"WBD_M0_TCP_PROBE_COST|WBD_M0_TCP_INFO",client+server)
    expected={"WBD_H3299_DELAYED_MIDDLE_RETRANS":"0",FLAG:str(enabled)}
    server_expected={**expected,FLAG:"0"}
    e=json.loads((d/"h3261-selector.json").read_text());assert e["client"]==expected and e["server_actual"]==server_expected
    net=json.loads((d/"physical-network-current.json").read_text());assert net["network_is_active"]=="true"
    cw=witness(client,"client",carrier,0);sw=witness(server,"server",carrier,0)
    groups={"client":group_witness(client,enabled,"Game"),"server":group_witness(server,0,"Game")}
    m=json.loads((d/("h3246-"+direction)/"receipt.json").read_text());full=json.loads((root/"result.json").read_text())["direct_cli_business"][d.name]
    assert full["profile"]==profile and full["stop"]["owned_tuns_removed"] and full["stop"]["android"]["joined_reader"] and full["stop"]["linux"]["joined_reader"]
    assert m["tcp_exact"] and m["seconds"]==60 and len(m["app"]["tcp"])==len(m["origin"]["tcp"])==1
    assert "received" in m["ping"] and m["voice"]["sent"]>=5700 and m["bulk"]["sent"]>=11400
    assert not re.search(r"H3307_PAIR_DOWN_(?:PENDING|ACCEPT)|H3306_ANDROID_GAME_ADMISSION_START|H3305_RAW_(?:ENGINE|RELAY|FD)_STOP ",client+server)
    w=d/("h3246-"+direction)
    active=json.loads((w/"netem-active.json").read_text());final=json.loads((w/"netem-final.json").read_text())
    assert set(active)==set(final)=={"m0droidtap0","m0droids0"}
    filters_active=json.loads((w/"netem-filter-active.json").read_text())
    filters_final=json.loads((w/"netem-filter-final.json").read_text())
    expected_selectors={"m0droids0":("10.248.79.3","10.248.79.2"),"m0droidtap0":("10.248.79.2","10.248.79.3")}
    assert set(filters_active["filters"])==set(filters_final["filters"])==set(expected_selectors)
    bypass={}
    for name,(src,dst) in expected_selectors.items():
        for snap in (filters_active,filters_final):
            topology=snap["topology"]
            assert topology["bridge"]=="m0droidbr0" and topology["client_ip"].split("/")[0]=="10.248.79.3" and topology["server_ip"].split("/")[0]=="10.248.79.2" and topology["origin_ip"].split("/")[0]=="198.19.79.2",topology
            selector=snap["selectors"][name]
            assert selector["src_ip"].split("/")[0]==src and selector["dst_ip"].split("/")[0]==dst and str(selector["ip_proto"]) in ("tcp","6") and selector["classid"]=="1:1",selector
            filters=[f for f in snap["filters"][name] if f.get("kind")=="flower" and f.get("options",{}).get("keys")]
            assert len(filters)==1,filters
            opt=filters[0]["options"];keys=opt["keys"]
            assert keys["src_ip"].split("/")[0]==src and keys["dst_ip"].split("/")[0]==dst and str(keys["ip_proto"]) in ("tcp","6"),keys
            assert opt.get("classid",opt.get("flowid"))=="1:1",opt
        for snap in (active,final):
            qs=[q for q in snap[name] if q["kind"]=="netem"];assert len(qs)==1,qs
            q=qs[0];assert q["parent"]=="1:1" and q["handle"]=="10:",q
            roots=[q for q in snap[name] if q["kind"]=="prio" and q.get("root")]
            assert len(roots)==1 and roots[0]["handle"]=="1:",roots
            ps=[q for q in snap[name] if q["kind"]=="pfifo" and q.get("parent")=="1:2"]
            assert len(ps)==1 and ps[0]["handle"]=="20:",ps
        q=next(q for q in final[name] if q["kind"]=="netem")
        p=next(q for q in final[name] if q["kind"]=="pfifo" and q.get("parent")=="1:2")
        assert q["packets"]>0 and q["drops"]>0,q
        if name=="m0droids0":assert p["packets"]>0,p
        assert p["drops"]==0,("unshaped LAN/ARP bypass queue dropped",name,p)
        bypass[name]={"packets":p["packets"],"drops":p["drops"],"bytes":p["bytes"],"netem_packets":q["packets"],"netem_drops":q["drops"]}

    rx=(m["origin"] if direction=="up" else m["app"])["tcp"][0];bins=rx["bins"]
    samples=json.loads((w/"cpu.json").read_text()); cpus={}
    valid=[x for x in samples if "host_cores" in x and "guest_cores" in x]
    assert len(valid)>=3
    for k in ("host_cores","guest_cores"):
        pc={}
        for a,b in zip(valid,valid[1:]):
            for c,x in b[k].items():
                if c not in a[k]: continue
                dif=[i-j for i,j in zip(x,a[k][c])]; total=sum(dif)
                if total<=0 or min(dif)<0: continue
                pc.setdefault(c,[]).append(100*(total-dif[3]-dif[4])/total)
        cpus[k]={c:dict(n=len(v),mean=sum(v)/len(v),max=max(v),ge95=sum(q>=95 for q in v)) for c,v in pc.items()}
        assert cpus[k]
    raw_path={role:[l for l in log.splitlines() if re.search(r"RAW_STALL|RAW_SEND|RAW_TX|RAW_CREDIT|H3305_RAW_SNDBUF|M4_|WORK_CREDIT|WORK_QUEUE|H3271_MIDDLE_ADMISSION|INGRESS|ELASTIC|FAIR_ADMISSION|QUEUE|ADMISSION|MAILBOX",l)] for role,log in (("client",client),("server",server))}
    raw_samples=dict(partial=sum("H3285_ANDROID_RAW_TX_FAULT" in l and "PartialErrnoUnavailable" in l for l in client.splitlines()),eagain=sum("H3285_ANDROID_RAW_TX_FAULT" in l and "Backpressure" in l for l in client.splitlines()))
    def logical_retry(x):
        rows=x["middle"]
        required=("bytes_sent","bytes_retrans","total_retrans","timeouts","recoveries","dsack_dups","undos","region_waves")
        assert rows and all(all(k in q and q[k].isdigit() for k in required) for q in rows),rows
        v={k:sum(int(q[k]) for q in rows) for k in required}
        first=v["bytes_sent"]-v["bytes_retrans"]
        assert first>=0,v
        return dict(**v,first_bytes=first,logical_retry_pct=100*v["bytes_retrans"]/first if first else None)
    logical={role:logical_retry(x) for role,x in (("client",cw),("server",sw))}
    bulk_role="client" if direction=="up" else "server"
    assert logical[bulk_role]["first_bytes"]>0
    unit_cpu={role:m["cpu"][role+"_ticks"]/(m["cpu"]["host_hz"] if role=="server" else 100)/(m["tcp_formal_bytes"]/(2**30)) for role in ("client","server")}
    return dict(profile=profile,direction=direction,arm=arm,status="VALID",client=cw,server=sw,
        logical_retry=logical,unit_cpu_s_gib=unit_cpu,cpu_cores=cpus,raw_samples=raw_samples,raw_path=raw_path,first30_mbps=sum(bins[:30])*8/30/1e6,last30_mbps=sum(bins[30:])*8/30/1e6,
        groups=groups,activated=bool(enabled and any(r["mtu_single_blocks"]>0 for r in groups["client"]["groups"] if r["class"]=="Mtu")),selectors=e,network=net,tcp_mbps=m["tcp_mbps"],tcp_positive_bins=sum(x>0 for x in bins),
        tcp_total_bytes=m["tcp_total_bytes"],tcp_formal_bytes=m["tcp_formal_bytes"],voice=m["voice"],bulk=m["bulk"],ping=m["ping"],cpu=m["cpu"],
        configured_fec=full.get("configured_fec"),observed_fec=full.get("observed_fec"),stop=full["stop"],netem_active=active,netem_final=final,filters_active=filters_active,filters_final=filters_final,bypass=bypass)
def main():
    root=Path(sys.argv[1]);rows=[]
    for case in os.environ["H3261_PLAN"].split(","):
        p,d,a=case.split(":")
        try:r=parse(root,p,d,a)
        except Exception as exc:r=dict(profile=p,direction=d,arm=a,status="INVALID",error=repr(exc))
        rows.append(r);print("H3313_ANDROID_LEG",json.dumps({k:v for k,v in r.items() if k not in ("client","server","netem_active","netem_final","raw_path","filters_active","filters_final")}),flush=True)
    ok=all(x["status"]=="VALID" for x in rows);pair=dict(profile=rows[0]["profile"],qualification=ok,directions={})
    if ok:
        for direction in sorted({x["direction"] for x in rows}):
            group=[x for x in rows if x["direction"]==direction]
            assert len(group)==2 and {x["arm"] for x in group}=={"copy0","copy1"},group
            comparable=all(min(x[k]["sent"] for x in group)>=.9*max(x[k]["sent"] for x in group) for k in ("voice","bulk"))
            pair["directions"][direction]=dict(offer_comparable=comparable,order=[x["arm"] for x in group],tcp_mbps=[x["tcp_mbps"] for x in group],voice_loss_pct=[x["voice"]["loss_pct"] for x in group],
                voice_p99=[x["voice"]["echo_rtt_ms"]["99"] for x in group],bulk_loss_pct=[x["bulk"]["loss_pct"] for x in group],
                actual_copy_activated=next(x["activated"] for x in group if x["arm"]=="copy1"),
                logical_retx=[x["logical_retry"]["client" if direction=="up" else "server"] for x in group],
                unit_cpu=[x["unit_cpu_s_gib"] for x in group],cpu_cores=[x["cpu_cores"] for x in group],raw_samples=[x["raw_samples"] for x in group],
                retx_original=[int(x["client" if direction=="up" else "server"]["stop"]["retx_copied"]) for x in group],
                receiver_suppressed=[x["server" if direction=="up" else "client"]["suppressed"] for x in group])
            ok &= comparable
    pair["qualification"]=ok
    (root/"h3313-android-fill-verdict.json").write_text(json.dumps(dict(rows=rows,pair=pair),indent=2))
    print("H3307_ANDROID_EXPLICIT_PAIR",json.dumps(pair),flush=True)
    if not ok:sys.exit(1)
if __name__=="__main__":main()
