"""H3299 Android actual weak-link Middle delayed-copy crossover."""
import json,os,re,sys
from pathlib import Path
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
                assert i+1<len(raw),(marker,"missing literal continuation",l)
                tail=raw[i+1]
                assert tail and not re.search(r"(?:\d{4}/\d\d/\d\d \d\d:\d\d:\d\d |H3299_|H3302_|WBD_|V4_PUBLIC_)",tail), (marker,"non-receipt continuation",l,tail)
                rebuilt=body[:inserted.start()]+tail
                if marker.endswith("START "):
                    assert re.fullmatch(r"H3299_DELAYED_RETRANS_START carrier=(normal|game2|game4) role=(client|server) enabled=[01] generation=\d+",rebuilt),rebuilt
                else:
                    assert re.fullmatch(r"H3299_DELAYED_RETRANS_STOP (?:[A-Za-z_][A-Za-z0-9_]*=(?:\d+|true|false) ?)+",rebuilt),rebuilt
                recon.append({"marker":marker,"raw":[l,tail],"reconstructed":rebuilt})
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
def l4_witness(log):
    opens=[dict(re.findall(r"(\w+)=([^\s]+)",l)) for l in log.splitlines() if "WBD_M0_L4_RING_OPEN " in l]
    active=[dict(re.findall(r"(\w+)=([^\s]+)",l)) for l in log.splitlines() if "WBD_M0_ARCH_L4 " in l and "active=1" in l]
    assert opens and active,(opens,active)
    assert all(x["actual_zerocopy"] in ("0","1") and int(x["slots"])>0 and int(x["ifindex"])>0 for x in opens),opens
    assert all(x["active"]=="1" and x["tx_only"]=="1" and x["actual_zerocopy"] in ("0","1") for x in active),active
    return dict(opens=opens,active=active)

def sndbuf_receipt(client,server,carrier,enabled):
    assert not any("H3305_RAW_SNDBUF_COLD " in l for l in server.splitlines()),"unexpected cold RAW buffer on L4 server"
    rows=[fields(l) for l in client.splitlines() if "H3305_RAW_SNDBUF_COLD " in l]
    assert rows,("missing actual cold RAW readback",carrier)
    game=carrier.startswith("game")
    initial="game_initial" if game else "initial";reasons=("game_initial","game_stall_reopen","game_lane_rekey") if game else ("initial","stall_reopen","route_reopen")
    expected_lanes=int(carrier[-1]) if game else 1
    for r in rows:
        assert r["role"]=="client" and r["reason"] in reasons,r
        assert r["enabled"] in (("1","true") if enabled else ("0","false")),r
        assert all(r[k].isdigit() for k in ("generation","fd","requested","before_effective","after_effective","port")),r
        assert r["family"]=="4" and int(r["port"])>0 and r["apply_ok"] in ("0","1","true","false"),r
        assert r["attempted"] in ("0","1","true","false") and "adjusted_effective" in r and "result" in r,r
        if enabled:
            assert int(r["requested"])==1048576,r
        else:
            assert r["attempted"] in ("0","false") and int(r["requested"])==0 and (not (int(r["before_effective"]) and int(r["after_effective"])) or r["before_effective"]==r["after_effective"]),r
    initial_rows=[r for r in rows if r["reason"]==initial]
    assert initial_rows,(carrier,rows)
    generations={r["generation"] for r in initial_rows}
    for g in generations:
        chosen=[r for r in initial_rows if r["generation"]==g]
        assert len(chosen)==expected_lanes and len({r["port"] for r in chosen})==expected_lanes and len({r["fd"] for r in chosen})==expected_lanes,(carrier,g,chosen)
    # New lane rekey can change port, so require cold readback for every
    # emitted fresh FD but do not equate a reused numeric fd with one lifetime.
    return rows

def adapt_receipt(client,server,enabled,cold):
    markers=("H3305_RAW_SNDBUF_ADAPT_SAMPLE ","H3305_RAW_SNDBUF_ADAPT_RESULT ","H3305_RAW_SNDBUF_ADAPT_REOPEN ","H3305_RAW_SNDBUF_ADAPT_STOP ")
    def rows(log,marker):return [fields(l) for l in log.splitlines() if marker in l]
    samples,results,reopens,stops=[rows(client,m) for m in markers]
    peer=[rows(server,m) for m in markers]
    assert stops and peer[3] and not any(peer[:3]),(stops,peer)
    def num(x,k):return int(x[k])
    def boolnum(x,k):assert x[k] in ("0","1","true","false"),x;return x[k] in ("1","true")
    for role,ls,on in (("client",stops,bool(enabled)),("server",peer[3],False)):
        for x in ls:
            assert x["role"]==role and boolnum(x,"enabled")==on,x
            assert all(num(x,k)>=0 for k in ("generation","probes","qualified","attempted","increased","effective")),x
            assert num(x,"increased")<=num(x,"attempted")<=1 and num(x,"attempted")<=num(x,"qualified")<=num(x,"probes"),x
            if not on:assert all(num(x,k)==0 for k in ("probes","qualified","attempted","increased","effective")),x
            if num(x,"increased"):assert num(x,"effective")>0,x
            else:assert num(x,"effective")==0,x
    if not enabled:
        assert not (samples or results or reopens),(samples,results,reopens)
    for x in samples:
        assert x["role"]=="client" and x["family"]=="4" and x["trigger"] in ("zero_eagain","partial"),x
        assert all(num(x,k)>=0 for k in ("generation","port","fd","submitted","copied")),x
        assert num(x,"port")>0 and num(x,"submitted")>num(x,"copied"),x
        assert (num(x,"copied")==0 if x["trigger"]=="zero_eagain" else num(x,"copied")>0),x
        assert all(num(x,k)>=-1 for k in ("before_effective","outq")),x
        assert num(x,"writable") in (-1,0,1) and num(x,"poll_error") in (-1,0,1),x
        if x["trigger"]=="partial" and boolnum(x,"pressure"):
            assert num(x,"before_effective")>0 and num(x,"poll_error")==0 and (num(x,"writable")==0 or num(x,"outq")>=(num(x,"before_effective")+1)//2),("unverified short write pressure",x)
        if boolnum(x,"eligible"):assert boolnum(x,"pressure") and 0<num(x,"before_effective")<=262144 and num(x,"poll_error")==0,x
    for x in results:
        assert x["role"]=="client" and x["family"]=="4" and x["trigger"] in ("zero_eagain","partial"),x
        assert all(num(x,k)>=0 for k in ("generation","port","fd")) and all(num(x,k)>=-1 for k in ("before_effective","after_effective")),x
        if boolnum(x,"increased"):assert boolnum(x,"apply_ok") and num(x,"after_effective")>num(x,"before_effective")>0,x
        assert any(s["generation"]==x["generation"] and s["fd"]==x["fd"] and s["trigger"]==x["trigger"] and boolnum(s,"eligible") for s in samples),("missing actual eligible trigger for result",x)
    for x in reopens:
        assert x["role"]=="client" and num(x,"requested")==1048576 and num(x,"expected_effective")>0,x
        assert any(r["generation"]==x["generation"] and boolnum(r,"increased") and num(r,"after_effective")==num(x,"expected_effective") for r in results),("reapply without real prior enlarge",x)
        if boolnum(x,"apply_ok"):assert num(x,"expected_effective")==num(x,"after_effective"),x
    attempted=sum(num(x,"attempted") for x in stops);increased=sum(num(x,"increased") for x in stops)
    assert attempted==len(results) and increased==sum(boolnum(x,"increased") for x in results),(stops,results)
    # Trigger scope is independently evidenced, not manufactured from selector or throughput.
    state="EXERCISED" if increased else "NOT_EXERCISED"
    return dict(state=state,samples=samples,results=results,reopens=reopens,stops=stops,peer_stops=peer[3])

def logical_retry(w):
    rows=w["middle"]
    sent=sum(int(x["bytes_sent"]) for x in rows);retx=sum(int(x["bytes_retrans"]) for x in rows)
    first=sent-retx
    return dict(first_bytes=first,retrans_bytes=retx,logical_retry_pct=(100*retx/first if first>0 else None),timeouts=sum(int(x["timeouts"]) for x in rows),dsack_dups=sum(int(x["dsack_dups"]) for x in rows))
def parse(root,profile,direction,arm):
    d=root/f"{profile}-{direction}-{arm}";enabled=int(arm[-1]);carrier="normal" if profile.startswith("normal") else ("game4" if profile.startswith("game4") else "game2")
    client=(d/"android-root-client.log").read_text(errors="replace");server=(d/"linux-server.log").read_text(errors="replace")
    assert f"WBD_CLIENT_QOS_APPLIED server=false priority=2 small=false carrier={carrier} backend=raw" in client
    assert f"WBD_CLIENT_QOS_APPLIED server=true priority=2 small=false carrier={carrier} backend=l4" in server
    assert not re.search(r"WBD_M0_TCP_PROBE_COST|WBD_M0_TCP_INFO",client+server)
    expected={"WBD_H3299_DELAYED_MIDDLE_RETRANS":"0","WBD_M0_RX_PACKET_STATS":"1","WBD_H3305_RAW_CREDIT":"0","WBD_H3305_RAW_RELAY":"0","WBD_H3305_RAW_SNDBUF":"0","WBD_H3305_RAW_SNDBUF_ADAPT":str(enabled)}
    server_expected=dict(expected,WBD_H3305_RAW_SNDBUF="0",WBD_H3305_RAW_SNDBUF_ADAPT="0")
    e=json.loads((d/"h3261-selector.json").read_text());assert e["client"]==expected and e["server_actual"]==server_expected
    net=json.loads((d/"physical-network-current.json").read_text());assert net["network_is_active"]=="true"
    cw=witness(client,"client",carrier,0);sw=witness(server,"server",carrier,0)
    raw_credit={role:[l for l in log.splitlines() if "H3305_" in l] for role,log in (("client",client),("server",server))}
    assert not re.search(r"H3305_RAW_(?:ENGINE|RELAY|FD)_STOP ",client+server), "rejected A1/B architecture appears in C-only run"
    assert carrier=="normal" and direction=="up"
    cold=sndbuf_receipt(client,server,carrier,0)
    adapt=adapt_receipt(client,server,enabled,cold)
    server_l4=l4_witness(server) if carrier=="normal" else {"backend":"l4","raw_l4_lines":[l for l in server.splitlines() if "WBD_M0_ARCH_L4" in l or "WBD_M0_L4_RING_OPEN" in l]}
    raw_path={role:[l for l in log.splitlines() if re.search(r"RAW_STALL|RAW_SEND|RAW_TX|RAW_CREDIT|FEC_MAX_PIPELINE|FIXED_REPAIR_STOP|M4_|WORK_CREDIT|WORK_QUEUE|H3271_MIDDLE_ADMISSION",l)] for role,log in (("client",client),("server",server))}
    m=json.loads((d/("h3246-"+direction)/"receipt.json").read_text());full=json.loads((root/"result.json").read_text())["direct_cli_business"][d.name]
    assert full["profile"]==profile and full["stop"]["owned_tuns_removed"]
    assert m["tcp_exact"] and m["seconds"]==60 and len(m["app"]["tcp"])==len(m["origin"]["tcp"])==1
    assert "received" in m["ping"] and m["voice"]["sent"]>=5700 and m["bulk"]["sent"]>=9000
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
    return dict(profile=profile,direction=direction,arm=arm,status="VALID",client=cw,server=sw,
        raw_credit=raw_credit,cold=cold,adapt=adapt,server_l4=server_l4,raw_path=raw_path,selectors=e,network=net,tcp_mbps=m["tcp_mbps"],tcp_positive_bins=sum(x>0 for x in bins),
        tcp_total_bytes=m["tcp_total_bytes"],tcp_formal_bytes=m["tcp_formal_bytes"],voice=m["voice"],bulk=m["bulk"],ping=m["ping"],cpu=m["cpu"],
        configured_fec=full.get("configured_fec"),observed_fec=full.get("observed_fec"),stop=full["stop"],netem_active=active,netem_final=final,filters_active=filters_active,filters_final=filters_final,bypass=bypass)
def main():
    root=Path(sys.argv[1]);rows=[]
    for case in os.environ["H3261_PLAN"].split(","):
        p,d,a=case.split(":")
        try:r=parse(root,p,d,a)
        except Exception as exc:r=dict(profile=p,direction=d,arm=a,status="INVALID",error=repr(exc))
        rows.append(r);print("H3305D_ANDROID_RAW_SNDBUF_ADAPT_LEG",json.dumps({k:v for k,v in r.items() if k not in ("client","server","netem_active","netem_final","raw_credit","raw_path","filters_active","filters_final","adapt")}),flush=True)
    ok=all(x["status"]=="VALID" for x in rows);pair=dict(profile=rows[0]["profile"],qualification=ok,directions={})
    if ok:
        for direction in (rows[0]["direction"],):
            assert direction in ("up","down") and all(x["direction"]==direction for x in rows),rows
            group=[x for x in rows if x["direction"]==direction]
            assert len(group)==2 and {x["arm"] for x in group}=={"copy0","copy1"},group
            comparable=all(min(x[k]["sent"] for x in group)>=.9*max(x[k]["sent"] for x in group) for k in ("voice","bulk"))
            pair["directions"][direction]=dict(offer_comparable=comparable,order=[x["arm"] for x in group],tcp_mbps=[x["tcp_mbps"] for x in group],voice_loss_pct=[x["voice"]["loss_pct"] for x in group],
                voice_p99=[x["voice"]["echo_rtt_ms"]["99"] for x in group],bulk_loss_pct=[x["bulk"]["loss_pct"] for x in group],
                raw_credit_requested=[0 for x in group],
                sndbuf_requested=[0 for x in group],
                sndbuf_adapt_requested=[int(x["arm"][-1]) for x in group],
                generated_logical=[logical_retry(x["client" if direction=="up" else "server"]) for x in group],
                retx_original=[int(x["client" if direction=="up" else "server"]["stop"]["retx_copied"]) for x in group],
                receiver_suppressed=[x["server" if direction=="up" else "client"]["suppressed"] for x in group])
            a0=next(x for x in group if x["arm"]=="copy0");a1=next(x for x in group if x["arm"]=="copy1")
            pair["directions"][direction]["adapt_causal"]={k:v for k,v in a1["adapt"].items() if k!="samples"}
            pair["directions"][direction]["adapt_causal"]["sample_count"]=len(a1["adapt"]["samples"])
            ok &= comparable
    pair["qualification"]=ok
    (root/"h3305d-android-raw-sndbuf-adapt-verdict.json").write_text(json.dumps(dict(rows=rows,pair=pair),indent=2))
    print("H3305D_ANDROID_RAW_SNDBUF_ADAPT_PAIR",json.dumps(pair),flush=True)
    if not ok:sys.exit(1)
if __name__=="__main__":main()
