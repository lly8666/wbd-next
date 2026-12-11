"""Runner-private origin metadata correlation; only gate states and counts escape."""
import re
from m0_route4_postauth_fixture import (_bounded_rows,read_app_gap,HELD_LINUX,HELD_MULTI_WIN)
from m0_down_ack_chain import report as ack_report
from m0_original_data_diag_cold import small,MASK,H

def check(ok,msg):
    if not ok:raise ValueError(msg)
def covers(start,size,s,n):
    return 0<n<H and 0<size<H and (s-start)&MASK<size and ((start+size-s-n)&MASK)<H
def cold_report(private,wlog,llog,rx,row):
    safe={"status":"NOT_MEASURED","reason":"INCOMPLETE_BUSINESS","original_not_observed_is_not_loss":True,
          "cross_endpoint_clock":"NOT_USED","sample_cap_decisions":2}
    if not (row.get("stop") and row.get("server",{}).get("stop") and row.get("normal_tcp300") and rx.get("rx_end")=="eof"):
        return safe
    try:
        raw=small(private/"linux.origin.bin",2048)
        h=raw[0].split()
        check(len(h)==4 and h[:2]==["R4O1","2"],"ORIGINAL_LIVE_LEDGER")
        count,unretained=map(int,h[2:])
        check(count==len(raw)-1 and count<=2,"ORIGINAL_LIVE_SCOPE_LIMIT")
        mm=re.findall(r"^WBD_M0_ORIGINAL_DATA_STOP mode=2 records=(\d+) unretained=(\d+) written=1\r?$",llog,re.M)
        check(mm==[(str(count),str(unretained))],"ORIGINAL_LIVE_ACTUAL_STOP")
        events=[tuple(map(int,r.split())) for r in raw[1:]]
        check(all(len(x)==14 for x in events),"ORIGINAL_LIVE_EVENT_WIDTH")
        rt=_bounded_rows(private/"linux.retry.bin",b"R4S1",HELD_LINUX,512)
        app=read_app_gap(private,wlog,rt,rx["app_gap_pulse"])
        ws=_bounded_rows(private/"win.bin",b"R4A2",HELD_MULTI_WIN,8)
        try:reverse=ack_report(private,"below",wlog,llog)
        except (AssertionError,ValueError,OSError,KeyError):
            reverse={"classification":"NOT_MEASURED"}
        candidates={v:(s[10],s[5],s[4],s[6],s[7]) for v,s in
                    (("below_receive_frontier", next((r[:5]+r[7:] for r in ws if r[0]==1 and r[5]==1),None)),
                     ("covers_receive_frontier", next((r[:5]+r[7:] for r in ws if r[0]==1 and r[5]==2),None))) if s}
        verdict=[]
        for reason,flow,gen,seq,span,at,pn,oseq,n,tv,te,made,enter,leave in events:
            check(reason in (1,2) and flow>0 and 0<span<H,"ORIGINAL_LIVE_REASON")
            recorded=pn>0
            if recorded:
                check(gen>0 and covers(oseq,n,seq,span) and made<=enter<=leave<=at,"ORIGINAL_LIVE_COPY_RANGE")
            else:
                check((oseq,n,tv,te,made,enter,leave)==(0,0,0,0,0,0,0),"ORIGINAL_LIVE_ABSENCE")
            found=[]
            settled=[]
            for label,key in candidates.items():
                if recorded and key==(pn,oseq,n,tv,te):
                    found.append((label,"SAME_ORIGINAL_FIXED6_COPY"))
                    continue
                same=[r for r in rt if r[9]==1 and gen>0 and r[10]==gen and r[2]>=at and
                      (key[0],key[1],key[2],key[3],key[4])==(r[1],r[5],r[8],r[6],r[7]) and covers(seq,span,r[5],r[8])]
                if len(same)==1:
                    found.append((label,"SAME_RANGE_LATER_REAL_RTO_COPY"))
                    settled.append((label,key))
            results=[]
            for label,what in found:
                info=app["candidates"][label]
                feedback="NOT_MEASURED"
                if what=="SAME_RANGE_LATER_REAL_RTO_COPY" and label=="below_receive_frontier":
                    # The old exact below classifier joins same original auth PN+full
                    # key to actual retry, pure same ACK WinXDP COPY -> Linux auth/FEC,
                    # accepted inbox and the actual owner; it can truthfully show
                    # duplicate/no advance, not only a successful recovery.
                    if reverse.get("classification","").startswith("EXACT_"):
                        feedback=reverse["classification"]
                results.append({"observed_packet":what,"windows_scope":label,
                    "windows_fec_stage":info["fec_result"],
                    "windows_inbox_accepted":info["native_inbox_accepted"],
                    "windows_owner":info["owner"],"covering_reverse_ack":feedback})
            verdict.append({"reason":"FIRST_RACK_OLDEST" if reason==1 else "FIRST_RTO_OLDEST",
                "original_attempt":"TRUE_FIXED6_L4_COPY" if recorded else "NOT_MEASURED",
                "same_range_windows_observations":results or "NOT_MEASURED"})
        return {**safe,"status":"SCOPED_OBSERVATION","reason":"PHASES_REPORTED_PER_EVENT",
                "retention_refused":unretained,"decisions":verdict,
                "local_app_pulse":app["app_gap_pulse"],"windows_scope":app["classification"]}
    except (AssertionError,ValueError,OSError,KeyError,IndexError) as e:
        # Keep performance factual even when the optional observer had no coverage.
        # Error messages can include private tuple/packet data; publish type only.
        return {**safe,"reason":"PRIVATE_LEDGER_UNAVAILABLE_OR_UNVERIFIED","check_class":type(e).__name__}
