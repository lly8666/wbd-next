"""H3294 exact Android RX batch crossover (flow-fair), no source scheduler change."""
import json,os,re,sys
from pathlib import Path
def fields(line):
    return dict(re.findall(r'([A-Za-z_][A-Za-z0-9_]*)=([^\s]+)',line))
def witness(log,role,lanes,fec,enabled):
    def get(tag):return [fields(x) for x in log.splitlines() if tag+" " in x and "role="+role in x]
    selected=get("H3289_GAME_RX_BATCH_SELECTED")
    assert selected and all(x["enabled"]==str(enabled) and x["lanes"]==str(lanes) and x["fec"]==str(fec) and x["explicit"]=="1" for x in selected),selected
    stop=get("H3289_GAME_RX_BATCH_STOP")
    assert stop and {int(x["lane"]) for x in stop}==set(range(1,lanes+1)),stop
    assert all(x["enabled"]==str(enabled) for x in stop),stop
    if enabled:
        assert sum(int(x["calls"]) for x in stop)>0 and sum(int(x["observed"]) for x in stop)>0,stop
        assert all(int(x["slots"])>0 and int(x["peak"])<=int(x["slots"]) for x in stop),stop
    else:assert all(int(x["slots"])==0 and int(x["calls"])==0 for x in stop),stop
    stats=get("H3289_GAME_RAW_RX_PACKET_STATS")
    assert stats and {int(x["lane"]) for x in stats if "packets" in x}==set(range(1,lanes+1)),stats
    return dict(selected=selected,stop=stop,fd_stats=stats,drops=sum(int(x["drops"]) for x in stats if "drops" in x),packets=sum(int(x["packets"]) for x in stats if "packets" in x))
def parse(root,profile,direction,arm):
    d=root/f"{profile}-{direction}-{arm}";enabled=int(arm[-1]);lanes=2 if profile=="game2-off4" else 4;fec=int(lanes==4);carrier=f"game{lanes}"
    client=(d/"android-root-client.log").read_text(errors="replace");server=(d/"linux-server.log").read_text(errors="replace")
    assert f"WBD_CLIENT_QOS_APPLIED server=false priority=2 small=false carrier={carrier} backend=raw" in client
    assert f"WBD_CLIENT_QOS_APPLIED server=true priority=2 small=false carrier={carrier} backend=l4" in server
    assert not re.search(r"WBD_M0_TCP_PROBE_COST|WBD_M0_TCP_INFO|H3288_SPARSE_ISOLATION_OWNER_START",client+server)
    expected={"WBD_H3288_SPARSE_ISOLATION":"0","WBD_H3289_GAME_RX_BATCH":str(enabled),"WBD_M0_RX_PACKET_STATS":"1"}
    e=json.loads((d/"h3261-selector.json").read_text());assert e["client"]==expected and e["server_actual"]==dict(expected,WBD_H3289_GAME_RX_BATCH="0")
    net=json.loads((d/"physical-network-current.json").read_text());assert net["network_is_active"]=="true"
    cw=witness(client,"client",lanes,fec,enabled)
    # L4 server does not have a RAW packet socket; validate actual batch selection and Stop, not synthetic fd stats.
    sw=[fields(x) for x in server.splitlines() if "H3289_GAME_RX_BATCH_SELECTED " in x and "role=server" in x]
    assert sw and all(x["enabled"]=="0" and x["explicit"]=="1" for x in sw)
    m=json.loads((d/"h3246-down/receipt.json").read_text());full=json.loads((root/"result.json").read_text())["direct_cli_business"][d.name]
    assert full["profile"]==profile and full["stop"]["owned_tuns_removed"]
    assert m["tcp_exact"] and m["seconds"]==60 and len(m["app"]["tcp"])==len(m["origin"]["tcp"])==1
    assert m["voice"]["sent"]>=5700 and m["bulk"]["sent"]>=90000 and "received" in m["ping"]
    rx=m["app"]["tcp"][0];bins=rx["bins"]
    return dict(profile=profile,direction=direction,arm=arm,status="VALID",client_rx=cw,server_rx_selected=sw,selectors=e,network=net,tcp_mbps=m["tcp_mbps"],tcp_positive_bins=sum(x>0 for x in bins),tcp_last5_bytes=sum(bins[-5:]),tcp_total_bytes=m["tcp_total_bytes"],tcp_formal_bytes=m["tcp_formal_bytes"],voice=m["voice"],bulk=m["bulk"],ping=m["ping"],cpu=m["cpu"],configured_fec=full.get("configured_fec"),observed_fec=full.get("observed_fec"),stop=full["stop"])
def main():
    root=Path(sys.argv[1]);rows=[]
    for case in os.environ["H3261_PLAN"].split(","):
        p,d,a=case.split(":")
        try:r=parse(root,p,d,a)
        except Exception as exc:r=dict(profile=p,direction=d,arm=a,status="INVALID",error=repr(exc))
        rows.append(r);print("H3294_ANDROID_RX_LEG",json.dumps(r),flush=True)
    off=next(x for x in rows if x["arm"]=="rx0");on=next(x for x in rows if x["arm"]=="rx1")
    ok=all(x["status"]=="VALID" for x in rows)
    pair=dict(profile=off["profile"],qualification=ok)
    if ok:
        comparable=all(min(off[k]["sent"],on[k]["sent"])>=.9*max(off[k]["sent"],on[k]["sent"]) for k in ("voice","bulk"))
        pair.update(offer_comparable=comparable,tcp_mbps=[off["tcp_mbps"],on["tcp_mbps"]],voice_loss_pct=[off["voice"]["loss_pct"],on["voice"]["loss_pct"]],voice_p99=[off["voice"]["echo_rtt_ms"]["99"],on["voice"]["echo_rtt_ms"]["99"]],bulk_loss_pct=[off["bulk"]["loss_pct"],on["bulk"]["loss_pct"]],real_fd_drops=[off["client_rx"]["drops"],on["client_rx"]["drops"]])
        ok &= comparable
    pair["qualification"]=ok
    (root/"h3294-android-rx-verdict.json").write_text(json.dumps(dict(rows=rows,pair=pair),indent=2))
    print("H3294_ANDROID_RX_PAIR",json.dumps(pair),flush=True)
    if not ok:sys.exit(1)
if __name__=="__main__":main()
