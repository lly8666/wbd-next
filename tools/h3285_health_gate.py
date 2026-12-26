#!/usr/bin/env python3
"""H3285 offline actual Health witness. Distinguish no due from failed copy; no synthetic traffic or probe enabling."""
import json,re,sys
from pathlib import Path
def fields(line):
    return dict(re.findall(r"([A-Za-z_][A-Za-z_0-9]*)=([^\s]+)",line))
def report(rows):
    events={role:{"tx":[],"rx":[],"due":[],"stall":[]} for role in ("client","server")}
    for x in rows:
        role=x.get("role")
        l=x.get("line","");d=fields(l)
        role=d.get("role",role)
        if role=="android-root-client.log":role="client"
        if role=="linux-server.log":role="server"
        if role not in events:continue
        t=x.get("t")
        if t is not None and not 4<=t<=112:continue
        event=dict(fields=d,t=t,line=l)
        if "H3285_HEALTH_TX_COPY " in l and d.get("retire") not in ("1","true"):events[role]["tx"].append(event)
        elif "H3285_HEALTH_TX_PRIORITY " in l:
            if d.get("kind")=="health":
                events[role]["due"].append(event)
                if d.get("outcome")=="Accepted":events[role]["tx"].append(event)
        elif "H3285_HEALTH_RX_SEEN " in l and int(d.get("count",0))>0:events[role]["rx"].append(event)
        elif "H3285_HEALTH_RX " in l and d.get("kind") in ("health","health_quality") and int(d.get("received",0))>0 and d.get("source","").startswith("authenticated_unique"):events[role]["rx"].append(event)
        elif "H3285_XDP_TX_STALL " in l:events[role]["stall"].append(event)
    directions={}
    for role,other in (("client","server"),("server","client")):
        sent,received=events[role]["tx"],events[other]["rx"]
        due=events[role]["due"]
        directions[role]=dict(accepted=len(sent),peer_seen=len(received),due=len(due),status="actual_both" if sent and received else "due_or_copy_unqualified" if due or sent else "rx_only_boundary" if received else "no_due_witness")
    return dict(events=events,directions=directions,actual_direction_count=sum(x["status"]=="actual_both" for x in directions.values()))
def load_linux(root):
    rows=[]
    receipt=json.loads((root/"receipt.json").read_text())
    gate=receipt["cycles"][0]["gate_ns"]
    for role in ("client","server"):
        path=root/(role+"-events.jsonl")
        for line in path.read_text().splitlines():
            x=json.loads(line)
            if x["phase"]=="load-1-start":rows.append(dict(role=role,line=x["line"],t=(x["monotonic_ns"]-gate)/1e9))
    return rows
if __name__=="__main__":
    root=Path(sys.argv[2]);mode=sys.argv[1]
    if mode=="linux":rows=load_linux(root)
    else:rows=json.loads(root.read_text())
    r=report(rows);out=(root/"h3285-health-verdict.json" if mode=="linux" else root.with_name("h3285-health-verdict.json"))
    out.write_text(json.dumps(r,indent=2)+"\n")
    print("H3285_HEALTH_ACTUAL",json.dumps(r["directions"]),flush=True)
    # At least one real sender/peer direction, and do not report success if a
    # due/copy-direction lacked any actual corresponding receipt.
    if len(sys.argv)>3 and sys.argv[3]=="required":
        assert r["actual_direction_count"]>0 and not any(x["status"]=="due_or_copy_unqualified" for x in r["directions"].values()),r["directions"]
