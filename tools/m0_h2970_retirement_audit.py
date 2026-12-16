#!/usr/bin/env python3
"""Read H2969 immutable traces. Separate benign late copies from lost recovery opportunity.
No packet injection, product rerun or changes to production receive policy."""
import collections as c,json,pathlib,sys
import m0_h2968_reconcile as h

def enough(k,ss,rr):
    missing=sorted(set(range(k))-ss)
    return h.rank([[h.coeff(r,j,k) for j in missing] for r in sorted(rr)])>=len(missing)

def inspect(tx,rx,pre,post):
    t,tu=tx;r,ru=rx
    table={x[0]:h.meta(x[2:]) for x in t["T"]}
    arrived=set(table)&set(pre)&set(post)
    u=h.tags(r,"U")
    # Preserve all observed replay dispositions, not just the last event per tag.
    x=c.defaultdict(set)
    for a in r["X"]:x[a[0]].add(" ".join(a[1:]))
    m=c.defaultdict(set)
    for tag in arrived:m[table[tag]["hash"]].add(tag)
    blocks=c.defaultdict(lambda:{"ks":set(),"tx":{},"arrival_s":set(),"arrival_r":set()})
    for tag,v in table.items():
        b=blocks[v["block"]]
        if v["kind"]==3:b["ks"].add(v["k"])
        else:b["tx"][v["index"]]=v
        if tag in arrived:b["arrival_r" if v["kind"]==3 else "arrival_s"].add(v["index"])
    d=c.defaultdict(list)
    for row in r["D"]:
        v=h.meta(row[2:10]);d[v["block"]].append((int(row[0]),v,row[-2],row[-1]))
    retired=c.defaultdict(list)
    for row in r["R"]:
        bid,reason,mask,k,touch=map(int,row)
        retired[bid].append((reason,mask,k,touch))
    out=c.defaultdict(set)
    for row in r["O"]:out[int(row[0])].add(int(row[1]))
    g=c.defaultdict(set)
    for row in r["G"]:g[row[6]].add(row[-1])
    stats=c.Counter();replay=c.Counter();examples=[]
    for bid,b in blocks.items():
        if len(b["ks"])!=1:continue
        k=next(iter(b["ks"]))
        if not 1<=k<=16 or set(b["tx"])!=set(range(k)):continue
        full=set(range(k));missing=full-out[bid]
        # Use the transmitter's actual k even when the retired block has
        # no parity metadata. A complete mask is sufficient evidence.
        masks=retired[bid];complete_at_retire=any(mask&((1<<k)-1)==((1<<k)-1) for _,mask,_,_ in masks)
        ev=sorted(d[bid],key=lambda v:v[0])
        admitted_s=set();admitted_r=set();active_s=set();active_r=set()
        last=None;timely_rank=False;retired_seen=False
        for at,v,reason,status in ev:
            if reason.startswith("retired_") or reason=="late_first_source":
                retired_seen=True
            if reason=="retired_incomplete_or_unknown" and v["kind"]==3:
                stats["retired_repair_events"]+=1
                if complete_at_retire:stats["retired_repair_complete_by_tx_k"]+=1
                elif not missing:stats["retired_repair_eventual_complete"]+=1
                else:stats["retired_repair_incomplete_end"]+=1
            if status!="ok" or reason!="accepted":continue
            if v["kind"]==2:admitted_s.add(v["index"])
            else:admitted_r.add(v["index"])
            # Last-touch window is exact only for accepted rows with no
            # intervening rejected cache mutation. Keep it as witness, not proof.
            if last is not None and at-last>150_000_000:
                active_s.clear();active_r.clear()
            if v["kind"]==2:active_s.add(v["index"])
            else:active_r.add(v["index"])
            last=at
            if active_r and enough(k,active_s,active_r):timely_rank=True
        if missing and enough(k,b["arrival_s"],b["arrival_r"]):
            stats["ideal_sufficient_missing_blocks"]+=1
            stats["ideal_sufficient_missing_sources"]+=len(missing)
            if masks and any(reason==0 for reason,_,_,_ in masks):stats["ideal_missing_sources_age_retired_block"]+=len(missing)
            if retired_seen:stats["ideal_missing_sources_explicit_retired_decision"]+=len(missing)
            if timely_rank:
                stats["timely_admitted_rank_candidate_missing_sources"]+=len(missing)
                if len(examples)<24:examples.append({"block":bid,"k":k,"missing":sorted(missing),"retirement":masks,
                    "events":[[at,v["kind"],v["index"],reason,status] for at,v,reason,status in ev]})
            elif enough(k,admitted_s,admitted_r):stats["accepted_union_rank_but_not_timely_missing_sources"]+=len(missing)
            else:stats["insufficient_accepted_rank_missing_sources"]+=len(missing)
        # Classify rows without decoder disposition by actual physical PN
        # decisions. A replay rejection is an explained boundary, not silence.
    by_hash={v["hash"]:v for v in table.values()}
    decoder_hash={h.meta(row[2:10])["hash"] for row in r["D"]}
    for key,ts in m.items():
        v=by_hash[key]
        if v["kind"]!=3 or key in decoder_hash:continue
        b=blocks[v["block"]];k=v["k"];missing=set(range(k))-out[v["block"]]
        why=set().union(*(x[tag] for tag in ts))
        if all(tag not in u and x[tag] for tag in ts):
            replay["logical_repair_all_copies_replay_rejected"]+=1
            if not missing:replay["all_replay_rejected_block_complete_end"]+=1
            else:
                replay["all_replay_rejected_block_incomplete_end"]+=1
                if enough(k,b["arrival_s"],b["arrival_r"]):replay["all_replay_rejected_ideal_sufficient_incomplete"]+=1
            for reason in why:replay["reason:"+reason]+=1
        else:replay["logical_repair_other_no_decoder"]+=1
    return {"retirement_and_rank":dict(stats),"replay":dict(replay),"timely_rank_examples":examples,
            "limit":"accepted-event timeline witness, not exact cache model; final completeness does not prove complete when rejected"}
def run(root):
    reports=[]
    for label in ("clean","ge20"):
        d=root/label
        old=json.loads((d/"audit.json").read_text())
        if label=="clean":
            reports.append({"label":label,"original_verdict":old["verdict"]});continue
        tx={role:h.trace(d/role) for role in ("client","server")}
        caps={key:h.pcap(d/(key+".pcap")) for key in ("pre-c","pre-s","post-c","post-s")}
        rows=[inspect(tx["client"],tx["server"],caps["pre-c"],caps["post-s"]),inspect(tx["server"],tx["client"],caps["pre-s"],caps["post-c"])]
        reports.append({"label":label,"original_verdict":old["verdict"],"directions":rows})
    report={"mode":json.loads((root/"ge20/audit.json").read_text())["mode"],"reports":reports}
    print("H2970_RETIREMENT_AUDIT",json.dumps(report),flush=True)
    return report
if __name__=="__main__":
    result=run(pathlib.Path(sys.argv[1]))
    pathlib.Path("h2970-review.json").write_text(json.dumps(result,indent=2)+"\n")
