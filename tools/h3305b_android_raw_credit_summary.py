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
def raw_engine_receipt(log,role,expected_raw,enabled):
    lines=[l for l in log.splitlines() if "H3305_RAW_ENGINE_STOP " in l]
    rows=[dict(re.findall(r"(\w+)=([^\s]+)",l)) for l in lines]
    # Explicit0/1 always exposes the cold engine Stop, even for L4.
    assert rows,("missing actual RAW engine Stop",role,expected_raw)
    assert expected_raw or not enabled
    keys=("generation","active_turns","limited_turns","zero_turns","blocked_native_inputs","waits","min_slots","actual_turns","submitted","copied","backpressure")
    for x in rows:
        assert x["role"]==role and x["enabled"] in (("true","1") if enabled else ("false","0")),x
        assert all(x[k].isdigit() for k in keys),x
        assert 0<=int(x["min_slots"])<=32 and int(x["copied"])<=int(x["submitted"]),x
        assert int(x["limited_turns"])<=int(x["active_turns"]) and int(x["backpressure"])<=int(x["actual_turns"]),x
        if not enabled:assert all(int(x[k])==0 for k in ("active_turns","limited_turns","zero_turns","blocked_native_inputs","waits")) and int(x["min_slots"])==32,x
    assert sum(int(x["actual_turns"]) for x in rows)>0 and sum(int(x["copied"]) for x in rows)>0,rows
    return rows

def raw_fd_receipt(log,role,enabled):
    rows=[dict(re.findall(r"(\w+)=([^\s]+)",l)) for l in log.splitlines() if "H3305_RAW_FD_STOP " in l]
    if not enabled:
        assert not rows,(role,"unexpected RAW FD hot counters for gate0/L4",rows)
        return rows
    assert rows and any(x["reason"]=="stop" for x in rows),(role,"missing gate1 RAW FD final Stop",rows)
    keys=("generation","fd","attempted","copied","partial","zero_eagain","limited","blocked","min_grant","readiness_checks","writable_reopens","grows","error_probes","end_limit")
    for x in rows:
        assert x["role"]==role and x["reason"] in ("stall_reopen","route_reopen","stop"),x
        assert all(x[k].isdigit() for k in keys),x
        assert int(x["copied"])<=int(x["attempted"]) and 0<=int(x["min_grant"])<=32 and 1<=int(x["end_limit"])<=32,x
        assert x["blocked_now"] in ("true","false","1","0"),x
    assert sum(int(x["copied"]) for x in rows)>0,rows
    return rows

def l4_witness(log):
    opens=[dict(re.findall(r"(\w+)=([^\s]+)",l)) for l in log.splitlines() if "WBD_M0_L4_RING_OPEN " in l]
    active=[dict(re.findall(r"(\w+)=([^\s]+)",l)) for l in log.splitlines() if "WBD_M0_ARCH_L4 " in l and "active=1" in l]
    assert opens and active,(opens,active)
    assert all(x["actual_zerocopy"] in ("0","1") and int(x["slots"])>0 and int(x["ifindex"])>0 for x in opens),opens
    assert all(x["active"]=="1" and x["tx_only"]=="1" and x["actual_zerocopy"] in ("0","1") for x in active),active
    return dict(opens=opens,active=active)

def new_gate_receipts(client_log,server_log,variant,enabled):
    relay_expected=variant=="relay" and bool(enabled)
    sndbuf_expected=variant=="sndbuf" and bool(enabled)
    output={}
    for role,log in (("client",client_log),("server",server_log)):
        relay=[fields(l) for l in log.splitlines() if "H3305_RAW_RELAY_STOP " in l]
        sndbuf=[fields(l) for l in log.splitlines() if "H3305_RAW_SNDBUF_COLD " in l]
        relay_on=role=="client" and relay_expected
        sndbuf_on=role=="client" and sndbuf_expected
        assert relay,("missing explicit RAW relay Stop",role)
        for r in relay:
            assert r["role"]==role and r["enabled"] in (("1","true") if relay_on else ("0","false")),r
            assert r["eligible"] in ("1","true","0","false"),r
            assert all(r[k].isdigit() for k in ("generation","limited_turns","zero_turns","granted_bytes","accepted_bytes","carry_packets")),r
            assert int(r["accepted_bytes"])<=int(r["granted_bytes"]),r
            if relay_on: assert r["eligible"] in ("1","true"),r
            else: assert r["eligible"] in ("0","false") and all(int(r[k])==0 for k in ("limited_turns","zero_turns","granted_bytes","accepted_bytes","carry_packets")),r
        if role=="server":
            assert not sndbuf,("L4 peer should have no RAW cold sendbuf receipt",sndbuf)
        else:
            assert sndbuf and any(r["reason"]=="initial" for r in sndbuf),("missing initial real RAW sendbuf readback",sndbuf)
            for r in sndbuf:
                assert r["role"]==role and r["reason"] in ("initial","stall_reopen","route_reopen"),r
                assert r["enabled"] in (("1","true") if sndbuf_on else ("0","false")),r
                assert all(r[k].isdigit() for k in ("generation","fd","requested","before_effective","after_effective")),r
                assert r["apply_ok"] in ("0","false","1","true"),r
                if sndbuf_on:assert int(r["requested"])==1048576,r
                else:assert int(r["requested"])==0 and (not (int(r["before_effective"]) and int(r["after_effective"])) or r["before_effective"]==r["after_effective"]),r
        output[role]=dict(relay=relay,sndbuf=sndbuf)
    return output

def logical_retry(w):
    rows=w["middle"]
    sent=sum(int(x["bytes_sent"]) for x in rows);retx=sum(int(x["bytes_retrans"]) for x in rows)
    first=sent-retx
    return dict(first_bytes=first,retrans_bytes=retx,logical_retry_pct=(100*retx/first if first>0 else None),timeouts=sum(int(x["timeouts"]) for x in rows),dsack_dups=sum(int(x["dsack_dups"]) for x in rows))
def parse(root,profile,direction,arm):
    d=root/f"{profile}-{direction}-{arm}";enabled=int(arm[-1]);variant=os.environ["H3305B_VARIANT"];assert variant in ("relay","sndbuf") and direction=="up";carrier="normal" if profile.startswith("normal") else ("game4" if profile.startswith("game4") else "game2")
    client=(d/"android-root-client.log").read_text(errors="replace");server=(d/"linux-server.log").read_text(errors="replace")
    assert f"WBD_CLIENT_QOS_APPLIED server=false priority=2 small=false carrier={carrier} backend=raw" in client
    assert f"WBD_CLIENT_QOS_APPLIED server=true priority=2 small=false carrier={carrier} backend=l4" in server
    assert not re.search(r"WBD_M0_TCP_PROBE_COST|WBD_M0_TCP_INFO",client+server)
    expected={"WBD_H3299_DELAYED_MIDDLE_RETRANS":"0","WBD_M0_RX_PACKET_STATS":"1","WBD_H3305_RAW_CREDIT":"1","WBD_H3305_RAW_RELAY":str(enabled) if variant=="relay" else "0","WBD_H3305_RAW_SNDBUF":str(enabled) if variant=="sndbuf" else "0"}
    server_expected=dict(expected,WBD_H3305_RAW_CREDIT="0",WBD_H3305_RAW_RELAY="0",WBD_H3305_RAW_SNDBUF="0")
    e=json.loads((d/"h3261-selector.json").read_text());assert e["client"]==expected and e["server_actual"]==server_expected
    net=json.loads((d/"physical-network-current.json").read_text());assert net["network_is_active"]=="true"
    cw=witness(client,"client",carrier,0);sw=witness(server,"server",carrier,0)
    raw_credit={role:[l for l in log.splitlines() if "H3305_" in l] for role,log in (("client",client),("server",server))}
    raw_engine={role:raw_engine_receipt(log,role,role=="client",role=="client") for role,log in (("client",client),("server",server))}
    raw_fd={role:raw_fd_receipt(log,role,role=="client") for role,log in (("client",client),("server",server))}
    server_l4=l4_witness(server)
    new_gate=new_gate_receipts(client,server,variant,enabled)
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
    return dict(profile=profile,direction=direction,arm=arm,variant=variant,status="VALID",client=cw,server=sw,
        raw_credit=raw_credit,raw_engine=raw_engine,raw_fd=raw_fd,new_gate=new_gate,server_l4=server_l4,raw_path=raw_path,selectors=e,network=net,tcp_mbps=m["tcp_mbps"],tcp_positive_bins=sum(x>0 for x in bins),
        tcp_total_bytes=m["tcp_total_bytes"],tcp_formal_bytes=m["tcp_formal_bytes"],voice=m["voice"],bulk=m["bulk"],ping=m["ping"],cpu=m["cpu"],
        configured_fec=full.get("configured_fec"),observed_fec=full.get("observed_fec"),stop=full["stop"],netem_active=active,netem_final=final,filters_active=filters_active,filters_final=filters_final,bypass=bypass)
def main():
    root=Path(sys.argv[1]);rows=[]
    for case in os.environ["H3261_PLAN"].split(","):
        p,d,a=case.split(":")
        try:r=parse(root,p,d,a)
        except Exception as exc:r=dict(profile=p,direction=d,arm=a,status="INVALID",error=repr(exc))
        rows.append(r);print("H3305B_ANDROID_RAW_CREDIT_LEG",json.dumps({k:v for k,v in r.items() if k not in ("client","server","netem_active","netem_final","raw_credit","raw_path","filters_active","filters_final")}),flush=True)
    ok=all(x["status"]=="VALID" for x in rows);pair=dict(profile=rows[0]["profile"],variant=os.environ["H3305B_VARIANT"],qualification=ok,directions={})
    if ok:
        for direction in (rows[0]["direction"],):
            assert direction in ("up","down") and all(x["direction"]==direction for x in rows),rows
            group=[x for x in rows if x["direction"]==direction]
            assert len(group)==2 and {x["arm"] for x in group}=={"copy0","copy1"},group
            comparable=all(min(x[k]["sent"] for x in group)>=.9*max(x[k]["sent"] for x in group) for k in ("voice","bulk"))
            pair["directions"][direction]=dict(offer_comparable=comparable,order=[x["arm"] for x in group],tcp_mbps=[x["tcp_mbps"] for x in group],voice_loss_pct=[x["voice"]["loss_pct"] for x in group],
                voice_p99=[x["voice"]["echo_rtt_ms"]["99"] for x in group],bulk_loss_pct=[x["bulk"]["loss_pct"] for x in group],
                raw_credit_requested=[1 for x in group],
                new_gate_requested=[int(x["arm"][-1]) for x in group],
                generated_logical=[logical_retry(x["client" if direction=="up" else "server"]) for x in group],
                retx_original=[int(x["client" if direction=="up" else "server"]["stop"]["retx_copied"]) for x in group],
                receiver_suppressed=[x["server" if direction=="up" else "client"]["suppressed"] for x in group])
            if os.environ["H3305B_VARIANT"]=="sndbuf":
                a0=next(x for x in group if x["arm"]=="copy0");a1=next(x for x in group if x["arm"]=="copy1")
                before=[int(r["after_effective"]) for r in a0["new_gate"]["client"]["sndbuf"]]
                after=[int(r["after_effective"]) for r in a1["new_gate"]["client"]["sndbuf"]]
                # All actual candidate FDs need an effective increase, not just a request.
                paired_increase=bool(before and after) and all(x>0 for x in before) and all(r["apply_ok"] in ("1","true") and int(r["before_effective"])>0 and int(r["after_effective"])>int(r["before_effective"]) and int(r["after_effective"])>max(before) for r in a1["new_gate"]["client"]["sndbuf"])
                pair["directions"][direction]["sndbuf_causal"]={"baseline_effective":before,"candidate_effective":after,"actual_effective_increase_all_fds":paired_increase,"state":"EXERCISED" if paired_increase else "NOT_EXERCISED"}
            else:
                a1=next(x for x in group if x["arm"]=="copy1");r=a1["new_gate"]["client"]["relay"]
                pair["directions"][direction]["relay_causal"]={"limited_turns":sum(int(x["limited_turns"]) for x in r),"zero_turns":sum(int(x["zero_turns"]) for x in r),"granted_bytes":sum(int(x["granted_bytes"]) for x in r),"accepted_bytes":sum(int(x["accepted_bytes"]) for x in r)}
            ok &= comparable
    pair["qualification"]=ok
    (root/"h3305b-android-raw-credit-verdict.json").write_text(json.dumps(dict(rows=rows,pair=pair),indent=2))
    print("H3305B_ANDROID_RAW_CREDIT_PAIR",json.dumps(pair),flush=True)
    if not ok:sys.exit(1)
if __name__=="__main__":main()
