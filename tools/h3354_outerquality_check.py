"""H3354 cold/periodic authenticated physical outer quality observer (fixture-only)."""
import json
def quality_snapshot(text,loss_direction):
    marker="WBD_CLIENT_OUTER_QUALITY_V1 "
    rows=[];invalid=[]
    for line in text.splitlines():
        if marker not in line:continue
        try:rows.append(json.JSONDecoder().raw_decode(line.split(marker,1)[1].lstrip())[0])
        except (ValueError,TypeError) as e:invalid.append(str(e))
    sessions=sorted({r.get("session") for r in rows if isinstance(r.get("session"),int)})
    r=rows[-1] if rows else {}
    ws=r.get("windows",[]);w=ws[0] if len(ws)==3 else {}
    loss_key=loss_direction+"_loss_bp";clean_key=("down" if loss_direction=="up" else "up")+"_loss_bp"
    def number(v):return isinstance(v,int) and not isinstance(v,bool)
    lh=w.get(loss_key);ch=w.get(clean_key)
    rtt=w.get("rtt_p50_ms")
    checks={
        "json_valid":bool(rows) and not invalid and len(sessions)==1,
        "updated":len(rows)>=3 and rows[-1].get("mono_ms",0)-rows[0].get("mono_ms",0)>=45000 and all(a.get("mono_ms",-1)<=b.get("mono_ms",-1) for a,b in zip(rows,rows[1:])),
        "windows_partial":[z.get("minutes") for z in ws]==[5,30,60] and all(z.get("partial") is True for z in ws),
        "enough_coverage":number(w.get("coverage_ms")) and w["coverage_ms"]>=45000,
        "fresh":number(r.get("age_ms")) and r["age_ms"]<=30000,
        "sent_samples":all(number(w.get(k)) and w[k]>=500 for k in ("up_sent","down_sent")),
        "rtt_near_400":number(rtt) and 300<=rtt<=650 and number(w.get("rtt_samples")) and w["rtt_samples"]>=2 and number(w.get("rtt_p95_ms")) and w["rtt_p95_ms"]>=rtt,
        "directional_ge20":number(lh) and 1000<=lh<=3000,
        "clean_near_zero":number(ch) and 0<=ch<=500,
        "separated":number(lh) and number(ch) and lh-ch>=1000,
    }
    return dict(rows=rows,invalid=invalid,sessions=sessions,last=r,checks=checks,qualifies=all(checks.values()),loss_direction=loss_direction,
        note="Last actual JSON only; null is unavailable, not zero. Short run intentionally partial. Qdisc uses actual all selected outer TCP; native excludes pure ACK.")
def direction_qdisc(deltas,ge_direction):
    assert set(deltas)=={"up","down"},deltas
    vals={}
    for d,q in deltas.items():
        p=q.get("packets",0);loss=q.get("drops",0)
        vals[d]=dict(q,drop_pct=100*loss/(p+loss) if p+loss else None)
    ok=all(q.get("packets",0)>0 and q.get("overlimits",0)==0 for q in vals.values())
    loss=vals[ge_direction]["drop_pct"];clean=vals["down" if ge_direction=="up" else "up"]
    return dict(directions=vals,qualified=ok and loss is not None and 10<=loss<=30 and clean["drops"]==0,ge_direction=ge_direction)
