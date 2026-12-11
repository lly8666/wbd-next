"""Join bounded per-owner episodes in runner temp; return classifications only."""
import re
from m0_route4_postauth_fixture import _bounded_rows,_joined_app_gap,HELD_MULTI_WIN
from m0_down_ack_chain import read_bounds,validate_linux,disposition,ack,at_least,COPY
from m0_original_data_diag_cold import small,MASK,H

FAILURE_STAGES=frozenset(("REVERSE_STOP","WIN_REAL_EVENT","WIN_OWNED_STOP","WIN_ROW_TOTAL","WIN_UNSCOPED","WIN_EPISODE_LAYOUT","WIN_EPISODE_BOUNDARY","WIN_CHANGED_OWNER","WIN_AMBIGUOUS_SCOPE_PN","WIN_TRAILING_SCOPE","LINUX_ROLLING_LEDGER","LINUX_EPISODE_COUNT","LINUX_ROLLING_STOP","LINUX_EPISODE_FIELDS","LINUX_OWNER_ADVANCE","LINUX_ORIGINAL_RANGE","LINUX_ORIGINAL_ABSENCE","LINUX_EMPTY_RETRY","LINUX_SAME_HEAD_RETRY","WIN_APP_EVENT_COUNT","WIN_APP_LOCAL_EVENT","WIN_APPLICATION_SCOPES",
    "LINUX_LEDGER_DECODE","WIN_PULSE_DECODE","WIN_SCOPE_DECODE","WIN_COVER_STOP",
    "LINUX_ACK_STOP","LINUX_ACK_ROW","WIN_COVER_ROW","REVERSE_LEDGER_DECODE","UNKNOWN_STAGE",
    "WIN_COVER_LEDGER_MISSING","WIN_COVER_LEDGER_FORMAT","WIN_COVER_LEDGER_UNREADABLE",
    "LINUX_ACK_LEDGER_MISSING","LINUX_ACK_LEDGER_FORMAT","LINUX_ACK_LEDGER_UNREADABLE"))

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

def cover_rows(private,name,role,mode,cap,stage):
    try:return read_bounds(private/name,role,mode,cap)
    except (FileNotFoundError,KeyError):check(False,stage+"_MISSING")
    except ValueError:check(False,stage+"_FORMAT")
    except OSError:check(False,stage+"_UNREADABLE")

def cover_witness(private,wlog,llog,rolling=False):
    """Read bounded true COPY evidence; a missing/enclosed row is not loss."""
    win_mode,linux_mode=(5,3) if rolling else (4,1)
    win=cover_rows(private,"win.acktx.bin",1,win_mode,3 if rolling else 1,"WIN_COVER_LEDGER")
    linux=cover_rows(private,"linux.ackrx.bin",2,linux_mode,6,"LINUX_ACK_LEDGER")
    wm=re.findall(rf"^WBD_ROUTE4_WIN_ACK_STOP mode={win_mode} generated=0 submitted=(\d+) copied=(\d+) uncertain=0 not_sent=0 written=1 row_width=160\r?$",wlog,re.M)
    lm=re.findall(rf"^WBD_ROUTE4_ACK_RX_STOP mode={linux_mode} scopes=(\d+) auth=(\d+) output_ok=1\r?$",llog,re.M)
    check(wm==[(str(len(win)),str(len(win)))],"WIN_COVER_STOP")
    check(len(lm)==1 and 0<=int(lm[0][0])<=3 and int(lm[0][1])==len(linux)
          and len(linux)<=2*int(lm[0][0]),"LINUX_ACK_STOP")
    reverse=[]
    for l in linux:
        try:
            pn,key=validate_linux(l,1)
            disposition(l,1)
        except ValueError:check(False,"LINUX_ACK_ROW")
        reverse.append((pn,key,l))
    seen=set()
    for bits,i,data_pn,owner,flow,front,g,enter,leave,pn,entry,key in win:
        pre,post=front>>32,front&MASK
        check(bits==(COPY&~1) and 1<=i<=3 and pn not in seen and data_pn>0 and owner>0 and flow>0 and pn>0 and entry>0
              and 0<g<=enter<=leave and 0<serial(post,pre)<H and at_least(ack(key),post),"WIN_COVER_ROW")
        seen.add(pn)
    check(all(a[1]<b[1] for a,b in zip(win,win[1:])),"WIN_COVER_ROW")
    return {w[1]:w for w in win},reverse,{
        "status":"BOUNDED_WINDOWS_VERIFIED",
        "window_selection":"SAME_HEAD_LATE_TRUE_COPY" if rolling else "FIRST_TRUE_COPY_WINDOWS",
        "windows_actual_copied_rows":len(win),
        "linux_bounded_rto_windows_armed":int(lm[0][0]),"linux_auth_rows":len(linux),
        "absence":"NOT_EVIDENCE_OF_LOSS"}

def matching_cover(win,linux,scope,why,data,gen,owner_row,anchors=()):
    """Join real owner advance, native ACK COPY and same ACK through Linux owner."""
    if win is None:return "NOT_MEASURED_NO_WIN_COVER_COPY"
    _,i,data_pn,owner,flow,front,g,enter,_,pn,_,key=win
    sid,wown,wflow,edge,_,_=scope
    trigger,seq,span,_,_=data
    post=front&MASK
    end=(seq+span)&MASK
    if (i,data_pn,owner,flow,front>>32)!=(sid,trigger,wown,wflow,edge):
        return "NOT_MEASURED_WIN_COPY_FOR_OTHER_DATA"
    if not (why=="owner_advanced" and owner_row is not None and owner_row[1]&1
            and owner_row[10]>>32==post and 0<serial(end,edge)<H and at_least(post,end)
            and owner_row[9]<=owner_row[11]<=g<=enter):
        return "NOT_MEASURED_WIN_COPY_OWNER_TIMING_OR_FRONTIER"
    target=(seq<<32)|end
    # Linux's armed window labels its actual copied anchor, not what caused the
    # peer ACK. A different anchor must be a real retry of this same decision.
    own_anchors={apn:(aseq<<32)|((aseq+an)&MASK) for apn,aseq,an in anchors}
    own_anchors[trigger]=target
    rows=[l for _,_,l in linux if l[1]==gen and own_anchors.get(l[6])==l[7]]
    if not rows:return "NOT_MEASURED_NO_LINUX_ROW_IN_THIS_RTO_SCOPE"
    same=[l for gp,gk,l in linux if gp==pn and gk==key and l[1]==gen]
    if len(same)>1:return "NOT_MEASURED_LINUX_ACK_NOT_UNIQUE"
    if len(same)!=1 or same[0] not in rows:return "NOT_MEASURED_NO_LINUX_SAME_ACK_PN_AND_HEADER"
    x=same[0]
    label=disposition(x,1)
    if label=="EXACT_OWNER_ADVANCED_UNA_OVER_RTO":
        if not (0<serial(end,x[9]>>32)<H and at_least(x[10],end)):
            return "NOT_MEASURED_LINUX_ACK_DID_NOT_ADVANCE_THIS_RANGE"
        return ("EXACT_WINDOWS_COVER_COPY_AND_LINUX_SAME_ACK_ADVANCED_UNA" if x[6]==trigger else
                "EXACT_WINDOWS_COVER_COPY_AND_LINUX_SAME_ACK_ADVANCED_UNA_SAME_HEAD_OTHER_ANCHOR")
    return label

def windows_report(private,wlog):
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
            owner_row=next((x[:5]+x[7:] for x in rows if x[0]==4 and x[5]==r[5]),None)
            candidates.append((key,result,owner_row))
        results.append(((i,gen,flow,edge,begin,closed),why,candidates))
    check(pos==len(wire),"WIN_TRAILING_SCOPE")
    return results

def cold_report(private,wlog,llog,rx,row,covering=False):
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
        anchors={}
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
                anchors.setdefault(j,[]).append((rpn,rseq,rsize))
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
        scopes=windows_report(private,wlog)
        check(len(scopes)<=len(p),"WIN_APPLICATION_SCOPES")
        win_ack,linux_ack={},[]
        rolling_covering=covering==2
        reverse={"status":"NOT_MEASURED","reason":"BELOW_ONLY_LEGACY_PROBE"}
        if covering:
            try:
                win_ack,linux_ack,reverse=cover_witness(private,wlog,llog,rolling=rolling_covering)
            except (AssertionError,ValueError,OSError,KeyError,IndexError,TypeError) as e:
                reverse={"status":"NOT_MEASURED","failure_stage":failure_code("REVERSE_LEDGER_DECODE",e)}
        joins=proofs=0
        win_summary=[]
        for scope,why,candidates in scopes:
            aggregate={"close":why,"candidate_stages":[]}
            for key,result,owner_row in candidates:
                matched=tracked.get(key,[])
                if len(matched)==1:
                    j,gen,kind=matched[0]
                    result["same_range_linux_record"]=kind
                    result["covering_reverse_ack"]="NOT_MEASURED"
                    if kind=="SAME_HEAD_REAL_RTO_COPY" and result.get("owner") is not None:
                        if covering and result["windows_scope"]=="covers_receive_frontier":
                            result["covering_reverse_ack"]=(
                                matching_cover(win_ack.get(scope[0]),linux_ack,scope,why,key,gen,owner_row,
                                               anchors.get(j,()) if rolling_covering else ())
                                if reverse["status"]=="BOUNDED_WINDOWS_VERIFIED" else "NOT_MEASURED_REVERSE_LEDGER_UNVERIFIED")
                            proofs+=result["covering_reverse_ack"] in (
                                "EXACT_WINDOWS_COVER_COPY_AND_LINUX_SAME_ACK_ADVANCED_UNA",
                                "EXACT_WINDOWS_COVER_COPY_AND_LINUX_SAME_ACK_ADVANCED_UNA_SAME_HEAD_OTHER_ANCHOR")
                        elif not covering and result["windows_scope"]=="below_receive_frontier":
                            result["covering_reverse_ack"]=matching_ack(private,wlog,llog,scope,(*key,gen))
                    decisions[j-1]["same_range_windows_observations"].append(result.copy())
                    joins+=1
                aggregate["candidate_stages"].append(result)
            win_summary.append(aggregate)
        for d in decisions:
            if not d["same_range_windows_observations"]:d["same_range_windows_observations"]="NOT_MEASURED"
        return {**safe,"status":"SCOPED_OBSERVATION","reason":"PHASES_REPORTED_PER_EVENT",
                "same_range_exact_forward_joins":joins,"same_rto_copy_cover_ack_owner_advance_joins":proofs,
                "covering_reverse_scope":reverse,"retention_refused":unretained,
                "decisions":decisions,"local_app_pulse":pulse,"windows_scopes":win_summary}
    except (AssertionError,ValueError,OSError,KeyError,IndexError,TypeError) as e:
        return {**safe,"reason":"PRIVATE_LEDGER_UNAVAILABLE_OR_UNVERIFIED","failure_stage":failure_code(boundary,e)}


def selftest():
    try:check(False,"WIN_APPLICATION_SCOPES")
    except PrivateStageError as e:assert failure_code("WIN_SCOPE_DECODE",e)=="WIN_APPLICATION_SCOPES"
    assert failure_code("LINUX_LEDGER_DECODE",ValueError("private PN and TCP header"))=="LINUX_LEDGER_DECODE"
    assert failure_code("private value",PrivateStageError("private value"))=="UNKNOWN_STAGE"
    from m0_down_ack_chain import AUTH,DIRECT,INBOX,OWNER,OK,SNAP,COVER,ADV
    from struct import pack
    # Same normal owned range, using serial wrap to keep identity strict.
    seq=MASK-99
    end=20
    key=bytes.fromhex("0a420002c0000202")+bytes((20,))+pack("!HHIIBBHHH",54393,5402,123,end,0x50,0x10,1024,0,0)+bytes(43)
    data=(901,seq,120,17,18)
    scope=(1,5,6,seq,11,100)
    owner=(4,0x31,0,0,120,seq,17,18,0,30,(end<<32)|seq,40)
    win=(COPY&~1,1,901,5,6,(seq<<32)|end,45,55,60,700,9,key)
    linux=(AUTH|DIRECT|INBOX|OWNER|OK|SNAP|COVER|ADV,7,700,2,1,3,901,
           (seq<<32)|end,4,(seq<<32)|100,end,key)
    exact="EXACT_WINDOWS_COVER_COPY_AND_LINUX_SAME_ACK_ADVANCED_UNA"
    def joined(w=win,ls=((700,key,linux),),d=data,g=7,o=owner):
        return matching_cover(w,ls,scope,"owner_advanced",d,g,o)
    assert joined()==exact
    assert joined(w=win[:6]+(35,)+win[7:])=="NOT_MEASURED_WIN_COPY_OWNER_TIMING_OR_FRONTIER"
    assert joined(g=8)=="NOT_MEASURED_NO_LINUX_ROW_IN_THIS_RTO_SCOPE"
    assert joined(d=(902,*data[1:]))=="NOT_MEASURED_WIN_COPY_FOR_OTHER_DATA"
    other=bytes((~key[0]&255,))+key[1:]
    assert joined(ls=((700,other,(*linux[:-1],other)),))=="NOT_MEASURED_NO_LINUX_SAME_ACK_PN_AND_HEADER"
    assert joined(ls=((700,key,linux),)*2)=="NOT_MEASURED_LINUX_ACK_NOT_UNIQUE"
    assert joined(w=None)=="NOT_MEASURED_NO_WIN_COVER_COPY"
    earlier=linux[:6]+(801,)+linux[7:]
    assert joined(ls=((700,key,earlier),))=="NOT_MEASURED_NO_LINUX_ROW_IN_THIS_RTO_SCOPE"
    assert matching_cover(win,((700,key,earlier),),scope,"owner_advanced",data,7,owner,
                          ((801,seq,120),))==exact+"_SAME_HEAD_OTHER_ANCHOR"
    assert matching_cover(win,((700,key,earlier),),scope,"owner_advanced",data,7,owner,
                          ((801,seq,119),))=="NOT_MEASURED_NO_LINUX_ROW_IN_THIS_RTO_SCOPE"
    # Go through the same cold_report entry as a completed weak-net business arm.
    from io import BytesIO
    from m0_down_ack_chain import ROW
    words=(2,18,7,seq,120,10,0,0,0,0,0,0,0,0,25,end,901,seq,120,17,18,20,*([0]*18))
    f=(1,1,12,0,120,2,0,seq,17,18,0,20,901,14)
    d=(2,0,12,0,120,2,0,seq,17,18,0,25,0,14)
    i=(3,1,0,0,120,2,0,seq,17,18,0,28,0,30)
    o=(4,0x31,0,0,120,2,0,seq,17,18,0,30,(end<<32)|seq,40)
    content={
        "linux.origin.bin":("R4O2 2 1 0\n"+" ".join(map(str,words))+"\n").encode(),
        "win.head-private":f"R4H2\n1 5 6 {seq} 11 425000011 100 0 4 owner_advanced\n".encode(),
        "win.bin":b"R4A2"+pack("<I",4)+b"".join(HELD_MULTI_WIN.pack(*r) for r in (f,d,i,o)),
        "win.acktx.bin":b"R4K1\1\4\0\0"+pack("<I",1)+ROW.pack(*win),
        "linux.ackrx.bin":b"R4K1\2\1\0\0"+pack("<I",1)+ROW.pack(*linux),
    }
    # BytesIO has no .open; keep the runner contract without writing private files.
    class MemoryFile:
        def __init__(self,b):self.b=b
        def open(self,mode):return BytesIO(self.b)
    class MemoryLedger:
        def __truediv__(self,name):return MemoryFile(content[name])
    wlog=("WBD_DOWN_APP_WAIT_EVENT_OPEN opened=1\n"
          "WBD_ROUTE4_POST_STORE rows=4 cap=24 overflow=0 invalid=0 written=1 row_width=48\n"
          "WBD_ROUTE4_POST_MULTI_SCOPE episodes=1 fec=1 dispatch=1 prefix=1 owner=1 private_written=1\n"
          "WBD_ROUTE4_WIN_ACK_STOP mode=4 generated=0 submitted=1 copied=1 uncertain=0 not_sent=0 written=1 row_width=160\n")
    llog=("WBD_M0_ORIGINAL_DATA_STOP mode=2 records=1 unretained=0 written=1\n"
          "WBD_ROUTE4_ACK_RX_STOP mode=1 scopes=1 auth=1 output_ok=1\n")
    rx=dict(rx_end="eof",app_gap_pulse={"status":"PULSED","episodes":[{"trigger_relative_s":12,"recovered_relative_s":13}]})
    row=dict(stop=True,server={"stop":True},normal_tcp300=True)
    good=cold_report(MemoryLedger(),wlog,llog,rx,row,covering=True)
    assert good["same_range_exact_forward_joins"]==good["same_rto_copy_cover_ack_owner_advance_joins"]==1
    bad=cold_report(MemoryLedger(),wlog.replace("mode=4","mode=1"),llog,rx,row,covering=True)
    assert bad["same_range_exact_forward_joins"]==1 and bad["same_rto_copy_cover_ack_owner_advance_joins"]==0
    assert bad["covering_reverse_scope"]["failure_stage"]=="WIN_COVER_STOP"
    content["win.acktx.bin"]=b"R4K1\1\5\0\0"+pack("<I",1)+ROW.pack(*win)
    content["linux.ackrx.bin"]=b"R4K1\2\3\0\0"+pack("<I",1)+ROW.pack(*earlier)
    content["linux.origin.bin"]=("R4O2 2 1 0\n"+" ".join(map(str,words[:22]+(801,seq,120,17,18,22)+words[28:]))+"\n").encode()
    good=cold_report(MemoryLedger(),wlog.replace("mode=4","mode=5"),llog.replace("mode=1","mode=3"),rx,row,covering=2)
    assert good["same_rto_copy_cover_ack_owner_advance_joins"]==1
    assert good["covering_reverse_scope"]["window_selection"]=="SAME_HEAD_LATE_TRUE_COPY"
    # Model the exact guest selector mismatch: an otherwise valid prior-mode
    # ledger cannot be called an empty/negative Windows observation.
    content["linux.ackrx.bin"]=b"R4K1\2\1\0\0"+pack("<I",1)+ROW.pack(*earlier)
    mismatch=cold_report(MemoryLedger(),wlog.replace("mode=4","mode=5"),llog,rx,row,covering=2)
    assert mismatch["covering_reverse_scope"]["failure_stage"]=="LINUX_ACK_LEDGER_FORMAT"
    assert mismatch["decisions"][0]["same_range_windows_observations"][0]["covering_reverse_ack"]=="NOT_MEASURED_REVERSE_LEDGER_UNVERIFIED"
    print("M0_ROLLING_COLD_ANONYMOUS_STAGE_PASS")
    print("M0_ROLLING_COLD_COVER_NATIVE_ACK_OWNER_EXACT_AND_NEGATIVE_PASS")

if __name__=="__main__":selftest()


