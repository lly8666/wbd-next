"""Summarize only actual native QoS receipts plus ordinary-UID business."""
import json, os, re, sys
from pathlib import Path

def quantile(v,q):
    values=sorted(v)
    return values[max(0,(q*len(values)+99)//100-1)] if values else None

def ready_turns(log,server,strict):
    rx=r"WBD_CLIENT_QOS_READY_STOP server="+str(server).lower()+r" generation=\d+ small="+str(strict).lower()+r" reordered_turns=(\d+)"
    found=re.findall(rx,log)
    if strict and not found:
        return None
    return sum(map(int,found))

def parse(root,mode,direction,arm):
    strict=arm=="strict";d=root/f"{mode}-{direction}-{arm}"
    client=(d/"android-root-client.log").read_text(errors="replace")
    server=(d/"linux-server.log").read_text(errors="replace")
    carrier="game2" if mode.startswith("game2") else "game4" if mode.startswith("game4") else "normal"
    small=str(strict).lower()
    csel=f"WBD_CLIENT_QOS_APPLIED server=false priority=2 small={small} carrier={carrier} backend=raw"
    ssel=f"WBD_CLIENT_QOS_APPLIED server=true priority=2 small={small} carrier={carrier} backend=l4"
    auth=bool(re.search(r"V4_PUBLIC_CLIENT_QOS_AUTHENTICATED role=server[^\n]+priority=2 scheduler="+str(int(strict))+r"\b",server))
    selectors=csel in client and ssel in server and auth
    counts=dict(client=ready_turns(client,False,strict),server=ready_turns(server,True,strict))
    m=json.loads((d/f"h3246-{direction}"/"receipt.json").read_text())
    full=json.loads((root/"result.json").read_text()).get("direct_cli_business",{}).get(d.name,{})
    # Full fixture receipt proves actual configured FEC mode and Stop,
    # not just the mixed test's data-transfer observations.
    stop=full.get("stop",{});actual_expected=full.get("profile")==mode
    integrity=(m["tcp_exact"] and m["tcp_mbps"]>0 and m["udp_sent"]>=.95*20*250 and
               m["udp_app_received"]>0 and m["ping"].get("received",0)>0 and
               actual_expected and stop.get("owned_tuns_removed",False))
    rtt=m["app"]["udp"]["rtt_ms"]
    actual_rx=m["origin"]["tcp"] if direction=="up" else m["app"]["tcp"]
    bins=[sum(f["bins"][i] for f in actual_rx) for i in range(m["seconds"])]
    role="client" if direction=="up" else "server"
    witness=counts[role] if strict else None
    status=("INVALID" if not selectors or not integrity or any(v is None for v in counts.values()) else
            "STRICT_ACTUAL_REORDER" if strict and witness>0 else
            "STRICT_NO_REORDER_OBSERVED" if strict else "FAIR_ACTUAL_BUSINESS")
    return dict(mode=mode,direction=direction,arm=arm,selectors=selectors,integrity=bool(integrity),status=status,
                reordered_turns=counts,tcp_mbps=m["tcp_mbps"],tcp_exact=m["tcp_exact"],
                tcp_positive_bins=sum(x>0 for x in bins),seconds=m["seconds"],tcp_last5_bytes=sum(bins[-5:]),
                udp_sent=m["udp_sent"],udp_origin_received=m["udp_origin_received"],udp_app_received=m["udp_app_received"],
                udp_echo_rtt_ms={str(q):quantile(rtt,q) for q in (50,95,99)},
                ping={k:v for k,v in m["ping"].items() if k!="raw"},cpu=m["cpu"],
                configured_fec=full.get("configured_fec"),observed_fec=full.get("observed_fec"),stop=stop)

def main():
    root=Path(sys.argv[1]);rows=[]
    for case in os.environ["H3261_PLAN"].split(","):
        mode,direction,arm=case.split(":")
        try:row=parse(root,mode,direction,arm)
        except Exception as e:row=dict(mode=mode,direction=direction,arm=arm,status="INVALID",error=repr(e))
        rows.append(row)
        print("H3287_QOS_LEG",json.dumps(row),flush=True)
    pairs=[]
    for mode,direction in sorted({(x["mode"],x["direction"]) for x in rows}):
        fair=next(x for x in rows if x["mode"]==mode and x["direction"]==direction and x["arm"]=="fair")
        strict=next(x for x in rows if x["mode"]==mode and x["direction"]==direction and x["arm"]=="strict")
        both=fair["status"]=="FAIR_ACTUAL_BUSINESS" and strict["status"]=="STRICT_ACTUAL_REORDER"
        pair=dict(mode=mode,direction=direction,qualified=both,fair_status=fair["status"],strict_status=strict["status"])
        if all("tcp_mbps" in x for x in (fair,strict)):
            pair.update(tcp_mbps=[fair["tcp_mbps"],strict["tcp_mbps"]],udp_received=[fair["udp_app_received"],strict["udp_app_received"]],
                        udp_p99=[fair["udp_echo_rtt_ms"]["99"],strict["udp_echo_rtt_ms"]["99"]],
                        reordered_turns=[fair["reordered_turns"],strict["reordered_turns"]])
        pairs.append(pair);print("H3287_QOS_PAIR",json.dumps(pair),flush=True)
    (root/"h3287-qos-verdict.json").write_text(json.dumps(dict(rows=rows,pairs=pairs),indent=2))
    # Unobserved strict reordering is not a proven failure of transport,
    # but it must not be advertised as an active scheduler qualification.
    if not all(x["qualified"] for x in pairs):sys.exit(1)
if __name__=="__main__":main()
