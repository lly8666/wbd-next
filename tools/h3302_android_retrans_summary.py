"""H3299 Android actual weak-link Middle delayed-copy crossover."""
import json,os,re,sys
from pathlib import Path
def fields(line):
    return dict(re.findall(r'([A-Za-z_][A-Za-z0-9_]*)=([^\s]+)',line))
def witness(log,role,carrier,enabled):
    starts=[fields(l) for l in log.splitlines() if "H3299_DELAYED_RETRANS_START " in l]
    stops=[fields(l) for l in log.splitlines() if "H3299_DELAYED_RETRANS_STOP " in l]
    assert len(starts)==len(stops)==1,(role,starts,stops)
    assert starts[0]["role"]==role and starts[0]["carrier"]==carrier and starts[0]["enabled"]==str(enabled),starts
    stop=stops[0];assert stop["enabled"]==str(bool(enabled)).lower(),stop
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
    return dict(start=starts[0],stop=stop,middle=middle,pair_tx=pair_tx,pair_rx=pair_rx,
        suppressed=sum(int(x["suppressed"]) for x in pair_rx),decoded=sum(int(x["decoded"]) for x in pair_rx))
def parse(root,profile,direction,arm):
    d=root/f"{profile}-{direction}-{arm}";enabled=int(arm[-1]);carrier="normal" if profile.startswith("normal") else ("game4" if profile.startswith("game4") else "game2")
    client=(d/"android-root-client.log").read_text(errors="replace");server=(d/"linux-server.log").read_text(errors="replace")
    assert f"WBD_CLIENT_QOS_APPLIED server=false priority=2 small=false carrier={carrier} backend=raw" in client
    assert f"WBD_CLIENT_QOS_APPLIED server=true priority=2 small=false carrier={carrier} backend=l4" in server
    assert not re.search(r"WBD_M0_TCP_PROBE_COST|WBD_M0_TCP_INFO",client+server)
    expected={"WBD_H3299_DELAYED_MIDDLE_RETRANS":str(enabled),"WBD_M0_RX_PACKET_STATS":"1"}
    e=json.loads((d/"h3261-selector.json").read_text());assert e["client"]==expected and e["server_actual"]==expected
    net=json.loads((d/"physical-network-current.json").read_text());assert net["network_is_active"]=="true"
    cw=witness(client,"client",carrier,enabled);sw=witness(server,"server",carrier,enabled)
    m=json.loads((d/("h3246-"+direction)/"receipt.json").read_text());full=json.loads((root/"result.json").read_text())["direct_cli_business"][d.name]
    assert full["profile"]==profile and full["stop"]["owned_tuns_removed"]
    assert m["tcp_exact"] and m["seconds"]==60 and len(m["app"]["tcp"])==len(m["origin"]["tcp"])==1
    assert "received" in m["ping"] and m["voice"]["sent"]>=5700 and m["bulk"]["sent"]>=9000
    w=d/("h3246-"+direction)
    active=json.loads((w/"netem-active.json").read_text());final=json.loads((w/"netem-final.json").read_text())
    assert set(active)==set(final)=={"m0droidtap0","m0droids0"}
    for name in active:
        qs=[q for q in final[name] if q["kind"]=="netem"];assert len(qs)==1,qs
        assert qs[0]["packets"]>0 and qs[0]["drops"]>0,qs
    rx=(m["origin"] if direction=="up" else m["app"])["tcp"][0];bins=rx["bins"]
    return dict(profile=profile,direction=direction,arm=arm,status="VALID",client=cw,server=sw,
        activated=int((cw if direction=="up" else sw)["stop"]["actual_copied"])>0,selectors=e,network=net,tcp_mbps=m["tcp_mbps"],tcp_positive_bins=sum(x>0 for x in bins),
        tcp_total_bytes=m["tcp_total_bytes"],tcp_formal_bytes=m["tcp_formal_bytes"],voice=m["voice"],bulk=m["bulk"],ping=m["ping"],cpu=m["cpu"],
        configured_fec=full.get("configured_fec"),observed_fec=full.get("observed_fec"),stop=full["stop"],netem_active=active,netem_final=final)
def main():
    root=Path(sys.argv[1]);rows=[]
    for case in os.environ["H3261_PLAN"].split(","):
        p,d,a=case.split(":")
        try:r=parse(root,p,d,a)
        except Exception as exc:r=dict(profile=p,direction=d,arm=a,status="INVALID",error=repr(exc))
        rows.append(r);print("H3299_ANDROID_RETRANS_LEG",json.dumps({k:v for k,v in r.items() if k not in ("client","server","netem_active","netem_final")}),flush=True)
    ok=all(x["status"]=="VALID" for x in rows);pair=dict(profile=rows[0]["profile"],qualification=ok,directions={})
    if ok:
        for direction in ("up","down"):
            group=[x for x in rows if x["direction"]==direction]
            assert len(group)==2 and {x["arm"] for x in group}=={"copy0","copy1"},group
            comparable=all(min(x[k]["sent"] for x in group)>=.9*max(x[k]["sent"] for x in group) for k in ("voice","bulk"))
            pair["directions"][direction]=dict(offer_comparable=comparable,order=[x["arm"] for x in group],tcp_mbps=[x["tcp_mbps"] for x in group],voice_loss_pct=[x["voice"]["loss_pct"] for x in group],
                voice_p99=[x["voice"]["echo_rtt_ms"]["99"] for x in group],bulk_loss_pct=[x["bulk"]["loss_pct"] for x in group],
                actual_copy_activated=next(x["activated"] for x in group if x["arm"]=="copy1"),
                retx_original=[int(x["client" if direction=="up" else "server"]["stop"]["retx_copied"]) for x in group],
                receiver_suppressed=[x["server" if direction=="up" else "client"]["suppressed"] for x in group])
            ok &= comparable
    pair["qualification"]=ok
    (root/"h3302-android-retrans-verdict.json").write_text(json.dumps(dict(rows=rows,pair=pair),indent=2))
    print("H3299_ANDROID_RETRANS_PAIR",json.dumps(pair),flush=True)
    if not ok:sys.exit(1)
if __name__=="__main__":main()
