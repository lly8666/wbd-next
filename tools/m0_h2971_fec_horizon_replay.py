#!/usr/bin/env python3
"""Counterfactual FEC age only, frozen authenticated input chronology.
Independent rank model; compare 150ms to observed outputs before interpreting alternatives.
No change to wire, RX policy, or actual product."""
import collections as c,heapq,json,pathlib,sys
import m0_h2968_reconcile as h

AGES=(150,200,250,300,400)
CAP=640
SPAN=1024
MAX_SYMBOL=1420 # conservative upper bound for each cached body, excludes allocator metadata

def model(events,age):
    age*=1_000_000
    live={};retired={};touch=[];ids=[];high=0;out=set();peak=peak_rows=rows=0
    count=c.Counter()
    # each active block: [last time, known k, source rows, repair rows]
    def expire(bid,why):
        nonlocal rows
        last,k,s,r=live.pop(bid)
        rows-=len(s)+len(r)
        retired[bid]=k
        count[why]+=1
    def oldest():
        while touch:
            at,bid=touch[0]
            if bid in live and live[bid][0]==at:return at,bid
            heapq.heappop(touch)
        return None
    for at,bid,kind,i,k in events:
        if not bid or bid<max(0,high-SPAN):count["span_reject"]+=1;continue
        if bid not in retired:
            high=max(high,bid)
            floor=max(0,high-SPAN)
            while ids and ids[0]<floor:
                old=heapq.heappop(ids)
                if old in live:expire(old,"reorder_retire")
            while (old:=oldest()) and at-old[0]>age:
                heapq.heappop(touch);expire(old[1],"age_retire")
        if bid in retired:
            known=retired[bid]
            if kind==2 and (bid,i) not in out and (known is None or i<known):out.add((bid,i))
            elif kind==3:count["retired_repair"]+=1
            continue
        if bid not in live:
            if len(live)>=CAP:
                old=oldest()
                expire(old[1],"pressure_retire")
            live[bid]=[at,None,set(),set()]
            heapq.heappush(ids,bid)
        b=live[bid];_,known,s,r=b
        if kind==2:
            if i in s or (known is not None and i>=known):continue
            s.add(i);out.add((bid,i));rows+=1
        else:
            if (known is not None and known!=k) or any(j>=k for j in s):continue
            if all(j in s for j in range(k)):continue
            if i in r:continue
            b[1]=known=k;r.add(i);rows+=1
        b[0]=at;heapq.heappush(touch,(at,bid))
        if known is not None:
            missing=set(range(known))-s
            if missing and len(r)>=len(missing):
                cols=sorted(missing)
                rank=h.rank([[h.coeff(j,col,known) for col in cols] for j in sorted(r)])
                if rank==len(missing):
                    s.update(missing);out.update((bid,j) for j in missing);rows+=len(missing)
        peak=max(peak,len(live));peak_rows=max(peak_rows,rows)
    return out,{"peak_active":peak,"peak_stored_symbols":peak_rows,
                "conservative_peak_body_bytes":peak_rows*MAX_SYMBOL,**count}

def replay_window(path):
    # Each Game physical lane's original opener is on its own RX worker.
    # A events omit Health/control PN, so observed span is a lower bound.
    gaps=[];unmapped=0
    for p in path.glob("*.trace"):
        high=-1;current=None
        for line in p.read_text().splitlines():
            a=line.split()
            if not a:continue
            if a[0]=="A":
                tag,pn=a[1],int(a[2]);high=max(high,pn);current=(tag,pn)
            elif a[0]=="X" and a[2]=="Retired":
                if current is not None and current[0]==a[1]:gaps.append(high-current[1])
                else:unmapped+=1
    return {"retired_fec_attempts_mapped":len(gaps),"unmapped":unmapped,
            "pn_gap_max_observed_lower_bound":max(gaps,default=0),
            "under_1024":sum(g<1024 for g in gaps),
            "under_2048":sum(g<2048 for g in gaps),
            "under_4096":sum(g<4096 for g in gaps)}

def direction(txpath,rxpath):
    t,tu=h.trace(txpath);r,ru=h.trace(rxpath)
    assert not tu and not ru
    table={h.meta(a[2:])["hash"] for a in t["T"]}
    events=[];unmatched=0
    for row in r["D"]:
        v=h.meta(row[2:10])
        if v["hash"] not in table:unmatched+=1;continue
        events.append((int(row[0]),v["block"],v["kind"],v["index"],v["k"]))
    events.sort(key=lambda a:a[0])
    actual={(int(a[0]),int(a[1])) for a in r["O"]}
    base,metrics=model(events,150)
    delta={"model_extra":len(base-actual),"model_missing":len(actual-base)}
    arms=[]
    for age in AGES:
        out,stats=(base,metrics) if age==150 else model(events,age)
        arms.append({"age_ms":age,"delivered":len(out),"new_vs_model150":len(out-base),"lost_vs_model150":len(base-out),
                     "new_vs_actual":len(out-actual),"lost_vs_actual":len(actual-out),**stats})
    return {"actual_output_count":len(actual),"unmatched_decoder_inputs":unmatched,"baseline_delta":delta,
            "baseline_exact":not unmatched and not any(delta.values()),"ages":arms,
            "pn_retirement_observed":replay_window(rxpath)}
def main(root,label="ge20"):
    p=root/label;old=json.loads((p/"audit.json").read_text())
    assert all(a["qualified"] for a in old["directions"])
    report={"mode":old["mode"],"directions":[direction(p/"client",p/"server"),direction(p/"server",p/"client")],
            "limit":"counterfactual from authenticated decoder inputs, not live CPU/latency or PN-change proof; body-size upper bound, not RSS; baseline must match observed output"}
    print("H2971_HORIZON",json.dumps(report),flush=True)
    pathlib.Path("h2971-review.json").write_text(json.dumps(report,indent=2)+"\n")
if __name__=="__main__":main(pathlib.Path(sys.argv[1]),sys.argv[2] if len(sys.argv)>2 else "ge20")
