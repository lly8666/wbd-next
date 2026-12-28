"""H3306D paired Android Game RAW pressure qualification; reuses A/B business verifier."""
import json,os,re,sys,types
from pathlib import Path
def choice(key):
    v=os.environ[key]
    assert v in ("0","1"),(key,v)
    return v
reserve=choice("H3306D_RESERVE")
admission=choice("H3306D_ADMISSION")
# Execute the same pinned A/B verifier with only the expected actual selected
# controls generalized to the independently selected A/B values shared by
# both D legs. No relaxed application, queue, netem, owner or Stop validation.
src=Path(__file__).with_name("h3306_android_game_admission_summary.py").read_text()
def replace(old,new):
    global src
    assert src.count(old)==1,old
    src=src.replace(old,new)
replace('WBD_H3306_ANDROID_GAME_RESERVE=str(int(arm=="reserve")),WBD_H3306_ANDROID_GAME_TCP_ADMISSION=str(int(arm=="admission"))','WBD_H3306_ANDROID_GAME_RESERVE=os.environ["H3306D_RESERVE"],WBD_H3306_ANDROID_GAME_TCP_ADMISSION=os.environ["H3306D_ADMISSION"]')
replace('if arm in ("reserve","admission"):', 'if os.environ["H3306D_RESERVE"]=="1" or os.environ["H3306D_ADMISSION"]=="1":')
for old,new in [('str(arm=="reserve").lower()','str(os.environ["H3306D_RESERVE"]=="1").lower()'),('("32" if arm=="reserve" else "0")','("32" if os.environ["H3306D_RESERVE"]=="1" else "0")'),('str(arm=="admission").lower()','str(os.environ["H3306D_ADMISSION"]=="1").lower()'),('bool(tcp_b)==(arm=="admission")','bool(tcp_b)==(os.environ["H3306D_ADMISSION"]=="1")')]:
    # The assertion line can contain the same expression twice (requested/selected).
    assert old in src,old
    src=src.replace(old,new)
base=types.ModuleType("h3306d_reused_ab")
exec(compile(src,"h3306_android_game_admission_summary.py","exec"),base.__dict__)
def fields(line):return base.fields(line)
def num(r,k):return int(r[k])
def on(r,k):
    assert r[k] in ("0","1"),r
    return r[k]=="1"
def records(log,marker):
    out=[];wall=None
    for i,l in enumerate(log.splitlines(),1):
        t=re.search(r"\b\d{4}/\d\d/\d\d \d\d:\d\d:\d\d\b",l)
        if t:wall=t.group(0)
        if marker in l:
            # A nearby timestamp is merely an anchor, not an event timestamp.
            r=fields(l[l.index(marker):]);r["line"]=i;r["raw"]=l
            r["nearest_preceding_log_wall_timestamp"]=wall
            out.append(r)
    return out
def adapt_receipt(client,server,carrier,enabled,cold):
    n=int(carrier[-1]);pre="H3306_GAME_RAW_SNDBUF_ADAPT_"
    samples,results,reopens,stops=[records(client,pre+x+" ") for x in ("SAMPLE","RESULT","REOPEN","STOP")]
    assert not any(pre in l for l in server.splitlines()),"D fired on server"
    if not enabled:
        assert not any((samples,results,reopens,stops)),(samples,results,reopens,stops)
        return dict(state="OFF",samples=[],results=[],reopens=[],stops=[])
    assert stops, "D selector on but no owner Stop witness"
    for x in samples+results+reopens+stops:
        assert x["role"]=="client" and 1<=num(x,"lane")<=n and num(x,"generation")>0,x
    for x in samples:
        assert x["family"]=="4" and num(x,"port")>0 and num(x,"fd")>=0,x
        assert x["trigger"] in ("zero_eagain","partial") and 0<=num(x,"copied")<num(x,"submitted"),x
        assert (num(x,"copied")==0)==(x["trigger"]=="zero_eagain"),x
        assert num(x,"writable") in (-1,0,1) and num(x,"poll_error") in (-1,0,1),x
        assert num(x,"before_effective")>=-1 and num(x,"outq")>=-1,x
        if on(x,"pressure"):
            assert num(x,"poll_error")==0
            if x["trigger"]=="partial":
                assert num(x,"before_effective")>0 and (num(x,"writable")==0 or 2*num(x,"outq")>=num(x,"before_effective")),x
        if on(x,"eligible"):assert on(x,"pressure") and 0<num(x,"before_effective")<=262144,x
    # One attempt on each actual owner until authorized cold rekey; match
    # eligible receipt and real increased capacity first, then exact reopen.
    seen=[]
    for x in results:
        assert x["family"]=="4" and x["trigger"] in ("zero_eagain","partial"),x
        assert num(x,"fd")>=0 and num(x,"port")>0 and num(x,"before_effective")>=-1 and num(x,"after_effective")>=-1,x
        key=tuple(x[k] for k in ("generation","lane","fd","port","trigger"))
        candidates=[s for s in samples if s["line"]<x["line"] and on(s,"eligible") and tuple(s[k] for k in ("generation","lane","fd","port","trigger"))==key and s["line"] not in seen]
        assert candidates,("unmatched grow attempt",x)
        s=candidates[-1];seen.append(s["line"])
        if on(x,"increased"):assert on(x,"apply_ok") and 0<num(x,"before_effective")<=262144 and num(x,"after_effective")>num(x,"before_effective"),x
    # Recovery logs preserve old/new fd and exact capacity; do not assert
    # an actual reopen if the pressure adjustment completely prevented it.
    recovery=records(client,"H3286_GAME_RAW_STALL_RECOVERY ")
    for x in reopens:
        assert num(x,"requested")==1048576 and num(x,"expected_effective")>0,x
        prior=[r for r in results if r["line"]<x["line"] and r["generation"]==x["generation"] and r["lane"]==x["lane"] and on(r,"increased") and num(r,"after_effective")==num(x,"expected_effective")]
        assert prior,("fresh capacity reapply without prior real growth",x)
        if on(x,"apply_ok"):assert num(x,"after_effective")==num(x,"expected_effective"),x
    for x in recovery:
        if x.get("result")=="reopened":
            assert int(x["old_sndbuf"])==int(x["new_sndbuf"]) and int(x["new_outq"])==0 and x["old_fence"]=="drained",x
            # If this lane was grown, the actual replacement must carry the
            # matching successful reapply witness (same numeric new fd).
            prior=[r for r in results if r["line"]<x["line"] and r["generation"]==x["generation"] and r["lane"]==x["lane"] and on(r,"increased") and num(r,"after_effective")==num(x,"old_sndbuf")]
            if prior:
                assert any(y["line"]<x["line"] and y["generation"]==x["generation"] and y["lane"]==x["lane"] and y["fd"]==x["new_fd"] and on(y,"apply_ok") for y in reopens),x
    gens={x["generation"] for x in stops}
    for g in gens:
        group=[x for x in stops if x["generation"]==g];assert len(group)==n and {num(x,"lane") for x in group}==set(range(1,n+1)),group
    for x in stops:
        assert 0<=num(x,"attempted")<=1 and num(x,"probes")>=num(x,"attempted") and num(x,"effective")>=0,x
        if num(x,"effective")>0:assert on(x,"attempted"),x
    # Same-owner counts reconcile exactly when no authenticated fresh rekey
    # occurred. Fresh rekeys reset per-owner state by design; event logs remain.
    rekey=[r for r in cold if r["reason"]=="game_lane_rekey"]
    if not rekey:
        assert sum(num(x,"attempted") for x in stops)==len(results), (stops,results)
        assert sum(num(x,"effective")>0 for x in stops)==sum(on(x,"increased") for x in results), (stops,results)
        assert sum(num(x,"probes") for x in stops)==len(samples), (stops,samples)
        for g in gens:
            for lane in range(1,n+1):
                assert sum(r["generation"]==g and num(r,"lane")==lane for r in results)<=1,(g,lane,results)
    return dict(state="EXERCISED" if any(on(x,"increased") for x in results) else "NOT_EXERCISED",samples=samples,results=results,reopens=reopens,stops=stops,recovery=recovery,rekey_cold=rekey)
def parse(root,p,d,a):
    out=base.parse(root,p,d,a)
    path=root/f"{p}-{d}-{a}"
    client=(path/"android-root-client.log").read_text(errors="replace");server=(path/"linux-server.log").read_text(errors="replace")
    carrier="game4" if p.startswith("game4") else "game2"
    out["D"]=adapt_receipt(client,server,carrier,a=="adapt",out["cold"])
    clock=json.loads((path/("h3246-"+d)/"h3306d-live-clock.json").read_text())
    assert isinstance(clock["release"],int) and clock["release"]>0,clock
    for event in clock["events"]:
        assert event["previous_host_observed_ns"] is None or event["previous_host_observed_ns"]<=event["host_observed_ns"],event
        event["observed_since_outer_release_ms"]=(event["host_observed_ns"]-clock["release"])/1e6
        event["previous_observed_since_outer_release_ms"]=(event["previous_host_observed_ns"]-clock["release"])/1e6 if event["previous_host_observed_ns"] is not None else None
    out["D"]["live_clock"]=clock
    out["m4"]={role:records(log,"M0_GAME_M4_TX_REJECT_BREAKDOWN ") for role,log in (("client",client),("server",server))}
    out["native_m4"]={role:records(log,"WBD_M0_TCP_M4_CLOCK carrier=game ") for role,log in (("client",client),("server",server))}
    assert all(out["m4"].values()) and all(out["native_m4"].values()),"missing physical or native M4 counts"
    return out
def main():
    root=Path(sys.argv[1]);rows=[]
    for case in os.environ["H3261_PLAN"].split(","):
        p,d,a=case.split(":")
        try:r=parse(root,p,d,a)
        except Exception as exc:r=dict(profile=p,direction=d,arm=a,status="INVALID",error=repr(exc))
        rows.append(r); print("H3306D_ANDROID_GAME_LEG",json.dumps({k:v for k,v in r.items() if k not in ("client","server","D","raw_credit","raw_path","netem_active","netem_final","filters_active","filters_final")}),flush=True)
    ok=len(rows)==2 and all(x["status"]=="VALID" for x in rows)
    pair=dict(profile=rows[0]["profile"],order=[r["arm"] for r in rows],qualification=ok,reserve=reserve,admission=admission)
    if ok:
        assert {r["arm"] for r in rows}=={"base","adapt"} and all(r["direction"]=="up" for r in rows)
        comparable=all(min(x[k]["sent"] for x in rows)>=.9*max(x[k]["sent"] for x in rows) for k in ("voice","bulk"))
        pair.update(offer_comparable=comparable,tcp_mbps=[x["tcp_mbps"] for x in rows],voice_loss_pct=[x["voice"]["loss_pct"] for x in rows],voice_p99=[x["voice"]["echo_rtt_ms"]["99"] for x in rows],bulk_loss_pct=[x["bulk"]["loss_pct"] for x in rows],ping=[x["ping"] for x in rows],cpu=[x["cpu"] for x in rows],logical_retry=[base.logical_retry(x["client"]) for x in rows],physical_reject=[x["m4"] for x in rows],native_m4=[x["native_m4"] for x in rows],D_state=[x["D"]["state"] for x in rows],D_samples=[len(x["D"]["samples"]) for x in rows],D_growth=[x["D"]["results"] for x in rows],D_recovery=[x["D"].get("recovery",[]) for x in rows])
        ok &= comparable
    pair["qualification"]=ok
    (root/"h3306d-android-game-raw-sndbuf-verdict.json").write_text(json.dumps(dict(rows=rows,pair=pair),indent=2))
    print("H3306D_ANDROID_GAME_RAW_PAIR",json.dumps(pair),flush=True)
    if not ok:sys.exit(1)
if __name__=="__main__":main()
