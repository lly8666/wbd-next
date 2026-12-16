#!/usr/bin/env python3
"""H2978 frozen endpoint witnesses; never infer network loss from capture absence."""
import collections as c,json,pathlib,re,sys
import m0_h2968_reconcile as h
import m0_h2971_fec_horizon_replay as replay

AGES=(150,400,600,800)
def direction(label,tx,rx,app_tx,app_rx):
    t,tu=tx;r,ru=rx
    sealed=c.Counter(a[0] for a in t["T"])
    raw=c.Counter(a[0] for a in r["RAW"])
    # Reuse the independent GF(256)/logical-row/application identity analysis
    # on positive endpoint observations only. These are NOT relay captures.
    d=h.direction(label,tx,rx,sealed,raw,app_tx,app_rx,False)
    d.pop("qualified")
    d["scope"]="ENDPOINT_TRACE_ONLY_NOT_INDEPENDENT_WIRE_QUALIFICATION"
    d["repair_sealed_without_raw_witness"]=d.pop("repair_network_missing")
    d.pop("repair_network_missing_appearances")
    d.pop("repair_pre")
    d["repair_raw_witness"]=d.pop("repair_arrival")
    d["repair_raw_appearances"]=d.pop("repair_arrival_appearances")
    for key in ("stage_gaps","repair_stage_gaps","stage_gap_examples"):
        for name in ("accepted_m4_no_pre","post_without_pre","host_ingress_no_raw"):
            d[key].pop(name,None)
    table={h.meta(a[2:])["hash"] for a in t["T"]}
    events=[];unmatched=0
    for row in r["D"]:
        v=h.meta(row[2:10])
        if v["hash"] not in table:
            unmatched+=1
            continue
        events.append((int(row[0]),v["block"],v["kind"],v["index"],v["k"]))
    events.sort(key=lambda a:a[0])
    actual={(int(a[0]),int(a[1])) for a in r["O"]}
    model400,stats400=replay.model(events,400)
    exact=(not tu and not ru and d["decoder_generation_count"]==1 and not unmatched
           and model400==actual)
    ages=[]
    for age in AGES:
        out,stats=(model400,stats400) if age==400 else replay.model(events,age)
        ages.append({"age_ms":age,"new_vs_observed":len(out-actual),
                     "lost_vs_observed":len(actual-out),**stats})
    d["decoder_chronology"]={"input_rows":len(events),"unmatched_inputs":unmatched,
        "actual_output_count":len(actual),"model400_extra":len(model400-actual),
        "model400_missing":len(actual-model400),"baseline_exact":exact,
        "age_counterfactuals":ages,
        "interpretation":"Only interpret age deltas if baseline_exact; decoder inputs already passed PN admission; not live latency/CPU/PN or network evidence."}
    d["distinct_authenticated_retired_pns"]=len({a[0] for a in r["X"] if len(a)>1 and a[1]=="Retired"})
    d["raw_witness_without_m4"]=len((set(raw)&set(sealed))-h.tags(t,"M4"))
    d["limit"]="Endpoint positive observations only; rank insufficiency may reflect incomplete RAW witness; no physical loss estimate or Windows socket-drop inference."
    return d

def main(root):
    p,=[x.parent for x in root.rglob("result.json") if x.parent.name=="h2975"]
    r=json.loads((p/"result.json").read_text())
    assert r["status"]=="MEASURED"
    t={role:h.trace(p/role) for role in ("client","server")}
    captures={}
    for name in ("pre-c","pre-s","post-s"):
        log=(p/(name+".capture.log")).read_text()
        counts={}
        for key,pattern in (("captured",r"(\d+) packets captured"),("kernel_drops",r"(\d+) packets dropped by kernel")):
            m=re.search(pattern,log)
            counts[key]=int(m[1]) if m else None
        captures[name]=counts
    directions=[direction("up",t["client"],t["server"],r["app_c"],r["app_s"]),
                direction("down",t["server"],t["client"],r["app_s"],r["app_c"])]
    report={"original_run":49774156207,"mode":r["mode"],"weak":r["weak"],
            "capture_receipts":captures,"directions":directions,
            "original_independent_audit":json.loads((p/"audit.json").read_text()) if (p/"audit.json").exists() else None,
            "scope":"OFFLINE_FROZEN_ENDPOINT_EVIDENCE; preserves original capture qualification; no new traffic"}
    pathlib.Path("h2979-review.json").write_text(json.dumps(report,indent=2)+"\n")
    # Print the relevant summaries, preserve full examples in the artifact.
    brief={**report,"original_independent_audit_present":report["original_independent_audit"] is not None}
    brief.pop("original_independent_audit")
    brief["directions"]=[{k:v for k,v in d.items() if not k.endswith("examples")} for d in directions]
    print("H2979_ENDPOINT_REVIEW",json.dumps(brief),flush=True)
if __name__=="__main__":main(pathlib.Path(sys.argv[1]))
