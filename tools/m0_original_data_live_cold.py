"""Join bounded per-owner episodes in runner temp; return classifications only."""
import re
from m0_route4_postauth_fixture import _bounded_rows,_joined_app_gap,HELD_MULTI_WIN
from m0_down_ack_chain import read_bounds,validate_linux,disposition,ack,COPY
from m0_original_data_diag_cold import small,MASK,H

FAILURE_STAGES=frozenset(("REVERSE_STOP","WIN_REAL_EVENT","WIN_OWNED_STOP","WIN_ROW_TOTAL","WIN_UNSCOPED","WIN_EPISODE_LAYOUT","WIN_EPISODE_BOUNDARY","WIN_CHANGED_OWNER","WIN_AMBIGUOUS_SCOPE_PN","WIN_TRAILING_SCOPE","LINUX_ROLLING_LEDGER","LINUX_EPISODE_COUNT","LINUX_ROLLING_STOP","LINUX_EPISODE_FIELDS","LINUX_OWNER_ADVANCE","LINUX_ORIGINAL_RANGE","LINUX_ORIGINAL_ABSENCE","LINUX_EMPTY_RETRY","LINUX_SAME_HEAD_RETRY","WIN_APP_EVENT_COUNT","WIN_APP_LOCAL_EVENT","WIN_APPLICATION_SCOPES",
    "LINUX_LEDGER_DECODE","WIN_PULSE_DECODE","WIN_SCOPE_DECODE","UNKNOWN_STAGE"))

class PrivateStageError(ValueError):
    pass

def check(ok,msg):
    if not ok:raise PrivateStageError(msg if msg in FAILURE_STAGES else "UNKNOWN_STAGE")

def failure_code(stage,error):
    if isinstance(error,PrivateStageError) and len(error.args)==1 and error.args[0] in FAILURE_STAGES:
        return error.args[0]
    return stage if stage in FAILURE_STAGES else "UNKNOWN_STAGE"

def serial(a,b):return (a-b)&MASK

def covers(start,size,p,n):
    return 0<n<H and 0<size<H and serial(p,start)<size and serial(start+size,p+n)<H

def matching_ack(private,wlog,llog,scope,r4):
    """Only credit the ACK owned by this exact below-frontier retry."""
    try:
        [w]=read_bounds(private/"win.acktx.bin",1,1,1)
        rows=read_bounds(private/"linux.ackrx.bin",2,1,6)
        bits,ordinal,trigger,owner,flow,front,g,enter,leave,pn,entry,key=w
        sid,wgen,wflow,edge,start,closed=scope
        if not (bits==COPY and (ordinal,trigger,owner,flow)==(sid,r4[0],wgen,wflow)
                and front>>32==front&MASK==edge and start<=g<=closed and g<=enter<=leave
                and pn>0 and entry>0 and serial(ack(key),edge)<H):return "NOT_MEASURED"
        wm=re.findall(r"^WBD_ROUTE4_WIN_ACK_STOP mode=1 generated=1 submitted=1 copied=1 uncertain=0 not_sent=0 written=1 row_width=160\r?$",wlog,re.M)
        lm=re.findall(r"^WBD_ROUTE4_ACK_RX_STOP mode=1 scopes=(\d+) auth=(\d+) output_ok=1\r?$",llog,re.M)
        check(len(wm)==len(lm)==1 and int(lm[0][0])<=3 and int(lm[0][1])==len(rows),"REVERSE_STOP")
        matched=[l for l in rows if validate_linux(l,1)==(pn,key) and l[6]==trigger and l[1]==r4[5]
                 and l[7]>>32==r4[1] and l[7]&MASK==(r4[1]+r4[2])&MASK]
        if len(matched)!=1:return "NOT_MEASURED"
        return disposition(matched[0],1)
    except (ValueError,AssertionError,KeyError,OSError):return "NOT_MEASURED"

def windows_report(private,wlog,tracked):
    check(bool(re.search(r"^WBD_DOWN_APP_WAIT_EVENT_OPEN opened=1\r?$",wlog,re.M)),"WIN_REAL_EVENT")
    wire=_bounded_rows(private/"win.bin",b"R4A2",HELD_MULTI_WIN,24)
    got=re.findall(r"^WBD_ROUTE4_POST_STORE rows=(\d+) cap=24 overflow=0 invalid=0 written=1 row_width=48\r?$",wlog,re.M)
    scopes=re.findall(r"^WBD_ROUTE4_POST_MULTI_SCOPE episodes=(\d+) fec=(\d+) dispatch=(\d+) prefix=(\d+) owner=(\d+) private_written=([01])\r?$",wlog,re.M)
    check(got==[str(len(wire))] and len(scopes)==1,"WIN_OWNED_STOP")
    n,f,d,p,o,priv=map(int,scopes[0])
    check(0<=n<=3 and bool(n)==bool(priv) and [f,d,p,o]==[sum(x[0]==k for x in wire) for k in range(1,5)],"WIN_ROW_TOTAL")
    if not n:
        check(not wire,"WIN_UNSCOPED")
        return []
    raw=small(private/"win.head-private",1024)
    check(raw[0]=="R4H2" and len(raw)==n+1,"WIN_EPISODE_LAYOUT")
    results=[]
    pos=prev_end=0
    previous=None
    pns=set()
    allowed={"stop","expired","stale","owner_advanced","app_resume"}
    for i,line in enumerate(raw[1:],1):
        *words,why=line.split()
        z,gen,flow,edge,begin,expire,closed,first,last=map(int,words)
        check(z==i and gen>0 and flow>0 and 0<=edge<=MASK and why in allowed and
              0<begin<=closed<=expire and expire-begin==425_000_000 and
              prev_end<=begin and first==pos and first<=last<=len(wire) and last-first<=8,"WIN_EPISODE_BOUNDARY")
        if previous is not None:
            check((gen,flow)==previous,"WIN_CHANGED_OWNER")
        pos=last;prev_end=closed;previous=(gen,flow)
        rows=wire[first:last]
        stage_info=_joined_app_gap(rows,[],edge,begin,closed)
        candidates=[]
        for r in rows:
            if r[0]!=1:continue
            f=r[:5]+r[7:]
            key=(f[10],f[5],f[4],f[6],f[7])
            check(key[0] not in pns,"WIN_AMBIGUOUS_SCOPE_PN");pns.add(key[0])
            bucket="below_receive_frontier" if r[5]==1 else "covers_receive_frontier"
            result={**stage_info[bucket]};result.pop("exact_linux_rto_copy_match",None)
            result["windows_scope"]=bucket
            result["same_range_linux_record"]="NOT_MEASURED"
            candidates.append((key,result))
        results.append(((i,gen,flow,edge,begin,closed),why,candidates))
    check(pos==len(wire),"WIN_TRAILING_SCOPE")
    return results

def cold_report(private,wlog,llog,rx,row):
    safe={"status":"NOT_MEASURED","reason":"INCOMPLETE_BUSINESS",
          "original_not_observed_is_not_loss":True,"cross_endpoint_clock":"NOT_USED"}
    if not (row.get("stop") and row.get("server",{}).get("stop") and row.get("normal_tcp300") and rx.get("rx_end")=="eof"):
        return safe
    boundary="LINUX_LEDGER_DECODE"
    try:
        raw=small(private/"linux.origin.bin",8192)
        h=raw[0].split()
        check(len(h)==4 and h[:2]==["R4O2","2"],"LINUX_ROLLING_LEDGER")
        count,unretained=map(int,h[2:])
        check(count==len(raw)-1 and count<=5,"LINUX_EPISODE_COUNT")
        seen=re.findall(r"^WBD_M0_ORIGINAL_DATA_STOP mode=2 records=(\d+) unretained=(\d+) written=1\r?$",llog,re.M)
        check(seen==[(str(count),str(unretained))],"LINUX_ROLLING_STOP")
        tracked={}
        decisions=[]
        local_owner=None
        for j,line in enumerate(raw[1:],1):
            kind,flow,gen,seq,span,at,pn,oseq,n,tv,te,made,enter,leave,ended,una,*rr=map(int,line.split())
            check(kind in (1,2) and flow>0 and 0<span<H and len(rr)==24,"LINUX_EPISODE_FIELDS")
            if local_owner is None:local_owner=flow
            check(flow==local_owner and (ended==0 and una==0 or at<=ended and 0<serial(una,seq)<H),"LINUX_OWNER_ADVANCE")
            decision={"reason":"RACK_OLDEST" if kind==1 else "RTO_OLDEST",
                "original_attempt":"TRUE_FIXED6_L4_COPY" if pn else "NOT_MEASURED",
                "local_sender_una":"COVERS_RANGE" if ended and serial(una,seq+span)<H else "ADVANCED_PARTIAL" if ended else "NO_MEASURED_ADVANCE_BEFORE_STOP",
                "local_decision_to_una_advance_s":round((ended-at)/1e6,6) if ended else None,
                "same_range_windows_observations":[],"actual_rto_copies_retained":0}
            decisions.append(decision)
            if pn:
                check(gen>0 and covers(oseq,n,seq,span) and made<=enter<=leave<=at,"LINUX_ORIGINAL_RANGE")
                tracked.setdefault((pn,oseq,n,tv,te),[]).append((j,gen,"SAME_ORIGINAL_FIXED6_COPY"))
            else:check((oseq,n,tv,te,made,enter,leave)==(0,0,0,0,0,0,0),"LINUX_ORIGINAL_ABSENCE")
            for k in range(0,len(rr),6):
                rpn,rseq,rsize,rtv,rte,rtime=rr[k:k+6]
                if not rpn:
                    check(not any(rr[k:k+6]),"LINUX_EMPTY_RETRY")
                    continue
                check(gen>0 and 0<rsize<H and at<=rtime and (not ended or rtime<=ended) and serial(seq,rseq)<rsize,"LINUX_SAME_HEAD_RETRY")
                key=(rpn,rseq,rsize,rtv,rte)
                tracked.setdefault(key,[]).append((j,gen,"SAME_HEAD_REAL_RTO_COPY"))
                decision["actual_rto_copies_retained"]+=1
        boundary="WIN_PULSE_DECODE"
        pulse=rx["app_gap_pulse"]
        p=pulse["episodes"]
        check(len(p)<=3 and pulse["status"]==("PULSED" if p else "NO_STEADY_GAP"),"WIN_APP_EVENT_COUNT")
        last=0
        for data in p:
            trigger,resume=data["trigger_relative_s"],data["recovered_relative_s"]
            check(10<=trigger<295 and last<=trigger and (resume is None or trigger<=resume),"WIN_APP_LOCAL_EVENT")
            last=resume if resume is not None else float("inf")
        boundary="WIN_SCOPE_DECODE"
        scopes=windows_report(private,wlog,tracked)
        check(len(scopes)<=len(p),"WIN_APPLICATION_SCOPES")
        joins=0
        win_summary=[]
        for scope,why,candidates in scopes:
            aggregate={"close":why,"candidate_stages":[]}
            for key,result in candidates:
                matched=tracked.get(key,[])
                if len(matched)==1:
                    j,gen,kind=matched[0]
                    result["same_range_linux_record"]=kind
                    result["covering_reverse_ack"]="NOT_MEASURED"
                    if kind=="SAME_HEAD_REAL_RTO_COPY" and result["windows_scope"]=="below_receive_frontier" and result.get("owner") is not None:
                        result["covering_reverse_ack"]=matching_ack(private,wlog,llog,scope,(*key,gen))
                    decisions[j-1]["same_range_windows_observations"].append(result.copy())
                    joins+=1
                aggregate["candidate_stages"].append(result)
            win_summary.append(aggregate)
        for d in decisions:
            if not d["same_range_windows_observations"]:d["same_range_windows_observations"]="NOT_MEASURED"
        return {**safe,"status":"SCOPED_OBSERVATION","reason":"PHASES_REPORTED_PER_EVENT",
                "same_range_exact_forward_joins":joins,"retention_refused":unretained,
                "decisions":decisions,"local_app_pulse":pulse,"windows_scopes":win_summary}
    except (AssertionError,ValueError,OSError,KeyError,IndexError,TypeError) as e:
        return {**safe,"reason":"PRIVATE_LEDGER_UNAVAILABLE_OR_UNVERIFIED","failure_stage":failure_code(boundary,e)}


def selftest():
    try:check(False,"WIN_APPLICATION_SCOPES")
    except PrivateStageError as e:assert failure_code("WIN_SCOPE_DECODE",e)=="WIN_APPLICATION_SCOPES"
    assert failure_code("LINUX_LEDGER_DECODE",ValueError("private PN and TCP header"))=="LINUX_LEDGER_DECODE"
    assert failure_code("private value",PrivateStageError("private value"))=="UNKNOWN_STAGE"
    print("M0_ROLLING_COLD_ANONYMOUS_STAGE_PASS")

if __name__=="__main__":selftest()

