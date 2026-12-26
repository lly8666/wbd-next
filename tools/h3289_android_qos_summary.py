"""H3289 actual Android native sparse isolation D0/D1 evidence. No inferred one-way latency."""
import json, os, re, sys
from pathlib import Path

def fields(line):
    return {k:v for k,v in re.findall(r'([A-Za-z_][A-Za-z0-9_]*)=([^\s]+)',line)}

def d_witness(text,role,carrier,enabled):
    starts=[fields(x) for x in text.splitlines() if "H3288_SPARSE_ISOLATION_START " in x]
    requested=[x for x in starts if x.get("role")==role and x.get("carrier")==carrier]
    assert requested and all(x.get("enabled")==str(enabled) and x.get("witness")==str(enabled) for x in requested),(role,carrier,requested)
    owner_start=[fields(x) for x in text.splitlines() if "H3288_SPARSE_ISOLATION_OWNER_START " in x]
    owner_stop=[fields(x) for x in text.splitlines() if "H3288_SPARSE_ISOLATION_OWNER_STOP " in x]
    owner_start=[x for x in owner_start if x.get("role")==role and x.get("carrier")==carrier]
    owner_stop=[x for x in owner_stop if x.get("role")==role and x.get("carrier")==carrier]
    stop=[fields(x) for x in text.splitlines() if "H3288_SPARSE_ISOLATION_STOP " in x]
    if enabled:
        assert owner_start and owner_stop and stop,(role,carrier,owner_start,owner_stop,stop)
        assert all(x.get("enabled")=="1" for x in owner_start)
        assert {x.get("generation") for x in owner_start}<={x.get("generation") for x in owner_stop}
        assert all(x.get("consistent")=="true" and int(x.get("invariant_errors","-1"))==0 for x in stop),stop
    else:
        assert not owner_start and not owner_stop and not stop,(owner_start,owner_stop,stop)
    total=lambda key:sum(int(x.get(key,"0")) for x in stop)
    return dict(start=requested,owner_start=owner_start,owner_stop=owner_stop,stop=stop,
                activations=total("activations"),admitted=total("admitted"),served=total("served"),
                migrations=total("migrations"),refused=total("refused"),peak=max([int(x.get("peak","0")) for x in stop] or [0]))

def parse(root,profile,direction,arm):
    enabled=int(arm[-1]);d=root/f"{profile}-{direction}-{arm}"
    client=(d/"android-root-client.log").read_text(errors="replace")
    server=(d/"linux-server.log").read_text(errors="replace")
    carrier="game2" if profile.startswith("game2") else "game4" if profile.startswith("game4") else "normal"
    csel=f"WBD_CLIENT_QOS_APPLIED server=false priority=2 small=true carrier={carrier} backend=raw"
    ssel=f"WBD_CLIENT_QOS_APPLIED server=true priority=2 small=true carrier={carrier} backend=l4"
    assert csel in client and ssel in server,(carrier,"actual QoS selectors missing")
    if carrier=="normal":assert re.search(r"V4_PUBLIC_CLIENT_QOS_AUTHENTICATED role=server[^\n]+priority=2 scheduler=1\b",server)
    assert not re.search(r"WBD_M0_TCP_PROBE_COST|WBD_M0_TCP_INFO",client+server),"probe output"
    selectors=json.loads((d/"h3261-selector.json").read_text())
    expected={"WBD_H3288_SPARSE_ISOLATION":str(enabled)}
    assert selectors["client"]==selectors["server_actual"]==expected
    c=d_witness(client,"client",carrier,enabled);s=d_witness(server,"server",carrier,enabled)
    m=json.loads((d/f"h3246-{direction}"/"receipt.json").read_text())
    full=json.loads((root/"result.json").read_text()).get("direct_cli_business",{}).get(d.name,{})
    stop=full.get("stop",{})
    assert full.get("profile")==profile and stop.get("owned_tuns_removed",False),(profile,full)
    assert m["tcp_exact"] and m["tcp_mbps"]>0 and m["seconds"]==60 and len(m["app"]["tcp"])==len(m["origin"]["tcp"])==1
    assert m["voice"]["sent"]>=.95*60*100 and m["bulk"]["sent"]>=.75*60*2000
    assert "received" in m["ping"],m["ping"]
    actual_rx=m["origin"]["tcp"] if direction=="up" else m["app"]["tcp"]
    bins=[sum(f["bins"][i] for f in actual_rx) for i in range(m["seconds"])]
    role="client" if direction=="up" else "server";w=(c if role=="client" else s)
    actual_active=bool(enabled and w["activations"] and (w["admitted"] or w["migrations"] or w["served"]))
    status=("D0_ACTUAL_BUSINESS" if not enabled else "D1_ACTIVE" if actual_active else "D1_ENABLED_DORMANT")
    return dict(profile=profile,direction=direction,arm=arm,status=status,workload="light_1tcp_2kpps",candidate_role=role,selectors=selectors,d_client=c,d_server=s,
                tcp_mbps=m["tcp_mbps"],tcp_exact=m["tcp_exact"],tcp_positive_bins=sum(x>0 for x in bins),tcp_last5_bytes=sum(bins[-5:]),
                seconds=m["seconds"],voice=m["voice"],bulk=m["bulk"],ping={k:v for k,v in m["ping"].items() if k!="raw"},cpu=m["cpu"],
                configured_fec=full.get("configured_fec"),observed_fec=full.get("observed_fec"),stop=stop)
def main():
    root=Path(sys.argv[1]);rows=[]
    for case in os.environ["H3261_PLAN"].split(","):
        profile,direction,arm=case.split(":")
        try:row=parse(root,profile,direction,arm)
        except Exception as e:row=dict(profile=profile,direction=direction,arm=arm,status="INVALID",error=repr(e))
        rows.append(row);print("H3289_ANDROID_QOS_LEG",json.dumps(row),flush=True)
    pairs=[]
    for profile,direction in sorted({(x["profile"],x["direction"]) for x in rows}):
        off=next(x for x in rows if x["profile"]==profile and x["direction"]==direction and x["arm"]=="d0")
        on=next(x for x in rows if x["profile"]==profile and x["direction"]==direction and x["arm"]=="d1")
        pair=dict(profile=profile,direction=direction,off_status=off["status"],on_status=on["status"])
        pair["qualified"]=off["status"]!="INVALID" and on["status"]!="INVALID"
        if pair["qualified"]:
            comparable=all(min(off[k]["sent"],on[k]["sent"])>=.9*max(off[k]["sent"],on[k]["sent"]) for k in ("voice","bulk"))
            continuous=min(off["tcp_positive_bins"],on["tcp_positive_bins"])>=45
            steady_offers=all(sum(n>=target for n in arm[k]["tx_bins"])>=45 for arm in (off,on) for k,target in (("voice",80),("bulk",1400)))
            jitter_comparable=all(abs(off[k]["late_over_10ms"]/off[k]["sent"]-on[k]["late_over_10ms"]/on[k]["sent"])<=limit for k,limit in (("voice",.10),("bulk",.20)))
            pair.update(offer_comparable=comparable,offer_steady_45s=steady_offers,offer_late_fraction_comparable=jitter_comparable,tcp_continuous_45s=continuous,pressure_baseline=off["voice"]["loss_pct"]>0.5,
                        tcp_mbps=[off["tcp_mbps"],on["tcp_mbps"]],voice_loss_pct=[off["voice"]["loss_pct"],on["voice"]["loss_pct"]],
                        voice_echo_p99_ms=[off["voice"]["echo_rtt_ms"]["99"],on["voice"]["echo_rtt_ms"]["99"]],
                        bulk_loss_pct=[off["bulk"]["loss_pct"],on["bulk"]["loss_pct"]])
            pair["qualified"] &= comparable
            pair["effect_classification"]=("UNQUALIFIED" if not comparable else
                "HEALTHY_BASELINE_NO_LOSS_IMPROVEMENT_CLAIM" if not pair["pressure_baseline"] else
                "ACTUAL_ACTIVE_PRESSURE_COMPARISON" if continuous and steady_offers and jitter_comparable and on["status"]=="D1_ACTIVE" else "NO_STEADY_ACTIVE_PRESSURE_WITNESS")
        pairs.append(pair);print("H3289_ANDROID_QOS_PAIR",json.dumps(pair),flush=True)
    (root/"h3289-android-qos-verdict.json").write_text(json.dumps(dict(rows=rows,pairs=pairs),indent=2))
    if not all(x["qualified"] for x in pairs):sys.exit(1)
if __name__=="__main__":main()
