#!/usr/bin/env python3
"""Separate same sealed physical record re-publication from logical FEC rows.
Frozen H2978 evidence only; M4 publication is not physical wire completion."""
import collections as c,json,pathlib,sys
import m0_h2968_reconcile as h

def direction(label,tx,rx,app_tx,app_rx):
    t,tu=tx;r,ru=rx
    table={};seals=c.Counter()
    for a in t["T"]:
        tag,pn=a[:2];m=h.meta(a[2:])
        assert tag not in table or table[tag]==(pn,m)
        table[tag]=(pn,m);seals[tag]+=1
    m4=c.Counter(a[0] for a in t["M4"] if a[0] in table)
    raw=c.Counter(a[0] for a in r["RAW"] if a[0] in table)
    rows=c.defaultdict(set);block_tags=c.defaultdict(set)
    for tag,(_,m) in table.items():
        rows[m["kind"],m["block"],m["index"],m["hash"]].add(tag)
        block_tags[m["block"]].add(tag)
    repeat={tag for tag,n in m4.items() if n>1}
    by_kind={}
    for kind,name in ((2,"source"),(3,"repair")):
        tags={tag for tag,(_,m) in table.items() if m["kind"]==kind}
        logical=[v for key,v in rows.items() if key[0]==kind]
        by_kind[name]={"distinct_sealed_tags":len(tags),"logical_rows":len(logical),
            "logical_rows_with_multiple_distinct_tags":sum(len(v)>1 for v in logical),
            "successful_m4_publications":sum(m4[tag] for tag in tags),
            "distinct_tags_republished":len(tags&repeat),
            "extra_same_tag_publications":sum(m4[tag]-1 for tag in tags&repeat),
            "max_publications_per_tag":max((m4[tag] for tag in tags),default=0),
            "republished_tags_with_raw_witness":len(tags&repeat&set(raw)),
            "raw_observed_tags_more_than_once":sum(raw[tag]>1 for tag in tags),
            "repeated_seal_tags":sum(seals[tag]>1 for tag in tags),
            "raw_without_m4":len((tags&set(raw))-set(m4))}
    arrived={app_tx["role"]+":"+str(n) for n in app_rx["received"]}
    out=c.Counter()
    for b,i,recovered,frame,app in r["O"]:
        if app not in arrived:continue
        b=int(b);i=int(i)
        key="fec_recovered" if recovered=="1" else "systematic"
        source_tags={tag for tag in block_tags[b] if table[tag][1]["kind"]==2 and table[tag][1]["index"]==i}
        exposed=bool(block_tags[b]&repeat)
        out[key]+=1
        out[key+("_block_with_same_tag_repeat" if exposed else "_block_without_same_tag_repeat")]+=1
        if source_tags&repeat:out[key+"_source_tag_republished"]+=1
    return {"direction":label,"unclosed_traces":tu+ru,"physical_and_logical":by_kind,
        "delivered_application_outputs":dict(out),
        "replay_dispositions":dict(c.Counter(a[1] for a in r["X"] if len(a)>1 and a[0] in table)),
        "app_sent":app_tx["sent"],"app_received":len(arrived),
        "scope":"same ciphertext tag M4 multiplicity is successful publication evidence, not wire completion. RAW multiplicity may include repeated descriptor access. Different Game lane tags do not add logical rank. Block exposure is not marginal causal attribution; timestamps/attempt identity not captured for M4/RAW. No counterfactual no-repair claim."}

def main(root):
    p,=[x.parent for x in root.rglob("result.json") if x.parent.name=="h2975"]
    r=json.loads((p/"result.json").read_text())
    assert r["status"]=="MEASURED"
    t={role:h.trace(p/role) for role in ("client","server")}
    report={"original_run":49774156207,"mode":r["mode"],"weak":r["weak"],
            "directions":[direction("up",t["client"],t["server"],r["app_c"],r["app_s"]),
                          direction("down",t["server"],t["client"],r["app_s"],r["app_c"])]}
    pathlib.Path("h2980-review.json").write_text(json.dumps(report,indent=2)+"\n")
    print("H2980_REPEAT_ATTRIBUTION",json.dumps(report),flush=True)
if __name__=="__main__":main(pathlib.Path(sys.argv[1]))
