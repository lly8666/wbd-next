"""Cold private ledger join for a real receive frontier, not an arrival guess."""
import re
import struct
from typing import NamedTuple

MASK=(1<<32)-1
HALF=1<<31
def serial(a,b):return (a-b)&MASK

class Stage(ValueError):pass
def check(ok,stage):
    if not ok:raise Stage(stage)

def lines(path,lim):
    with path.open("rb") as f:b=f.read(lim+1)
    check(0<len(b)<=lim,"LEDGER_LENGTH")
    return b.decode("ascii").splitlines()

def win_scopes(path,wlog,count):
    cap=re.findall(r"^WBD_ROUTE4_POST_MULTI_SCOPE episodes=(\d+) fec=\d+ dispatch=\d+ prefix=\d+ owner=\d+ private_written=([01])\r?$",wlog,re.M)
    check(len(cap)==1,"WIN_SCOPE_STOP")
    n,present=map(int,cap[0])
    check(count<=n<=3 and present==int(n>0),"WIN_SCOPE_COUNT")
    if not n:return []
    h=lines(path,1024)
    check(len(h)==n+1 and h[0]=="R4H2","WIN_SCOPE_LAYOUT")
    out=[]
    cursor=0
    for i,line in enumerate(h[1:],1):
        *data,why=line.split()
        j,owner,flow,pre,begin,expire,close,first,last=map(int,data)
        check(i==j and owner>0 and flow>0 and 0<=pre<=MASK and 0<begin<=close<=expire
              and expire-begin==425_000_000 and 0<=cursor==first<=last<=24 and why in {"stop","stale","expired","owner_advanced","app_resume"},
              "WIN_SCOPE_FIELDS")
        if out:check((owner,flow)==out[-1][:2] and out[-1][4]<=begin,"WIN_SCOPE_OWNER")
        cursor=last
        out.append((owner,flow,pre,begin,close))
    return out

def win_records(private,wlog):
    w=lines(private/"win.frontier.bin",2048)
    magic,n=w[0].split()
    n=int(n)
    check(magic=="WFR1" and len(w)==n+1 and 0<=n<=3,"WIN_FRONTIER_LAYOUT")
    check(re.findall(r"^WBD_M0_FRONTIER_WIN_STOP captured=(\d+) written=1\r?$",wlog,re.M)==[str(n)],"WIN_FRONTIER_STOP")
    s=win_scopes(private/"win.head-private",wlog,n)
    out=[]
    before=0
    for row in w[1:]:
        i,owner,flow,pre,seq,k,ts,tv,te,pn,start,done,post=map(int,row.split())
        check(before<i<=len(s) and all(0<=v<=MASK for v in (pre,seq,tv,te,post))
              and 0<k<=65535 and ts in (0,1) and pn>=0 and (ts or tv==te==pn==0),"WIN_FRONTIER_FIELDS")
        tag=s[i-1]
        check((owner,flow,pre)==tag[:3] and tag[3]<=start<=tag[4] and start<=done
              and 0<serial(post,pre)<HALF and serial(pre,seq)<k,"WIN_FRONTIER_OWNER_ADVANCE")
        before=i
        out.append((i,pn,seq,k,ts,tv,te,post,done))
    return s,out

class Attempt(NamedTuple):
    ordinal:int
    pn:int
    generated:int
    entered:int
    copied_at:int
    seq:int
    tsval:int
    tsecr:int
    size:int
    copied:int
    reserved:int
    generation:int
    @property
    def key(self):return self.pn,self.seq,self.size,self.tsval,self.tsecr

class Decision(NamedTuple):
    flow:int
    generation:int
    head:int
    opened:int
    finished:int

R4S1_ROW=struct.Struct("<5Q3IH2BI")
R4S1_LIMIT=512

def sparse_rows(private,llog):
    stops=re.findall(r"^WBD_ROUTE4_RTO_SPARSE_STOP generated=(\d+) resolved=(\d+) copied=(\d+) unresolved=(\d+) overflow=(\d+) invalid=(\d+) row_width=60\r?$",llog,re.M)
    check(len(stops)==1,"SPARSE_STOP_UNAVAILABLE")
    generated,resolved,copied,unresolved,overflow,invalid=map(int,stops[0])
    check(0<=copied<=resolved<=min(R4S1_LIMIT,generated)
          and unresolved==generated-resolved and overflow==max(0,generated-R4S1_LIMIT),
          "SPARSE_STOP_COUNTS")
    check(not invalid,"SPARSE_STOP_INVALID")
    with (private/"linux.retry.bin").open("rb") as f:
        b=f.read(8+R4S1_LIMIT*R4S1_ROW.size+1)
    check(len(b)==8+R4S1_ROW.size*resolved and b[:8]==b"R4S1"+struct.pack("<I",resolved),
          "SPARSE_LAYOUT")
    rows=[Attempt(*v) for v in R4S1_ROW.iter_unpack(b[8:])]
    previous=0
    copied_pns=set()
    for r in rows:
        check(previous<r.ordinal<=min(R4S1_LIMIT,generated) and r.generation>0
              and 0<r.generated<=r.entered<=r.copied_at and r.size>0 and not r.reserved
              and r.copied==int(r.pn>0) and (not r.copied or r.pn not in copied_pns),"SPARSE_ROW")
        if r.copied:copied_pns.add(r.pn)
        previous=r.ordinal
    check(len(copied_pns)==copied,"SPARSE_COPY_COUNT")
    return rows,{"status":"EMPTY" if not generated else "BOUNDED_RTO_LEDGER",
                 "scoped_generated":generated,"settled":resolved,"actual_copied":copied,
                 "settled_without_copy_proof":resolved-copied,
                 "unresolved_within_cap":unresolved-overflow,"outside_observation_cap":overflow}

def window_cover_copy(private,wlog,scopes,win_events):
    # Independent Windows proof: the reverse Linux observer can be empty.
    from m0_down_ack_chain import ack,read_bounds
    win=read_bounds(private/"win.acktx.bin",1,5,3)
    stop=re.findall(r"^WBD_ROUTE4_WIN_ACK_STOP mode=5 generated=0 submitted=(\d+) copied=(\d+) uncertain=0 not_sent=0 written=1 row_width=160\r?$",wlog,re.M)
    check(stop==[(str(len(win)),str(len(win)))],"WIN_COVER_COPY_STOP")
    result={}
    last=0
    for bits,i,data_pn,owner,flow,front,g,enter,leave,pn,entry,key in win:
        pre,post=front>>32,front&MASK
        check(bits==6 and last<i<=len(scopes) and data_pn>0 and pn>0 and entry>0 and 0<g<=enter<=leave
              and (owner,flow,pre)==scopes[i-1][:3] and 0<serial(post,pre)<HALF
              and serial(ack(key),post)<HALF,"WIN_COVER_COPY_ROW")
        last=i
        if i not in win_events:continue
        data,after,done=win_events[i]
        if data_pn==data[0] and post==after and done<=enter:
            # Both endpoints' observers reference route4::stamp, but these
            # deltas use only the Windows instance of the clock.
            result[i]={"frontier_done_to_submit_ms":round((enter-done)/1000,3),
                       "frontier_done_to_copy_ms":round((leave-done)/1000,3)}
    return result

def retry_report(private,wlog,llog,scopes,win_events,decisions,anchors):
    report={"status":"NOT_MEASURED","missing_rows_are_not_packet_loss":True,
            "reverse_ack_consumption_not_implied_by_windows_copy":True,
            "cross_endpoint_clock":"NOT_USED"}
    try:
        attempts,stop=sparse_rows(private,llog)
    except (ValueError,OSError) as e:
        return {**report,"reason":str(e) if isinstance(e,Stage) else "SPARSE_LEDGER_UNAVAILABLE"}
    if not attempts:return {**report,"ledger":stop,"reason":"NO_SETTLED_RTO_ROWS"}
    # Exact scoped tuple is guaranteed by the producer. The sparse ABI does
    # not contain a flow ID: infer local flow ONLY via an exact PN/header/
    # epoch anchor in the already verified owner decision, then require
    # each other row to fit that decision's lifetime and head serial range.
    hits={}
    copy_by_key={}
    records={}
    for r in attempts:
        ds=[j for j,d in enumerate(decisions)
            if d.generation==r.generation and d.opened<=r.generated
            and (not d.finished or r.generated<=d.finished) and serial(d.head,r.seq)<r.size]
        if len(ds)!=1:continue
        j=ds[0]
        records.setdefault(j,[]).append(r)
        if r.copied:
            copy_by_key[r.key]=(j,r)
            exact,near=anchors.get((j,r.key),(None,None))
            if exact==r.copied_at or exact is None and near is not None and r.entered<=near<=r.copied_at:
                hits[r.key]=(j,r)
    def simultaneous_old(f,r):
        if r.copied_at<f.entered:return "OLD_DUPLICATE_LINUX_COPY_BEFORE_FILL_COPY"
        if f.copied_at<r.generated:return "OLD_DUPLICATE_GENERATED_AFTER_FILL_COPY"
        if f.copied_at<r.entered:return "OLD_DUPLICATE_LINUX_COPY_AFTER_FILL_COPY_GENERATION_NOT_LATER_PROVEN"
        return "LINUX_COPY_WINDOWS_OVERLAP_OR_EQUAL"
    old={}
    try:
        from m0_original_data_live_cold import windows_report
        for scope,_,candidates in windows_report(private,wlog):
            i=scope[0]
            for key,result,_ in candidates:
                _,seq,size,_,_=key
                if (key in copy_by_key and result["windows_scope"]=="below_receive_frontier"
                     and serial(scope[3],seq+size)<HALF):
                    j,r=copy_by_key[key]
                    old.setdefault(j,[]).append((i,r))
    except (ValueError,AssertionError,OSError,IndexError,KeyError,TypeError):
        old={}
    try:
        covers=window_cover_copy(private,wlog,scopes,win_events)
    except (ValueError,AssertionError,OSError,IndexError,KeyError,TypeError):
        covers={}
    def ms(t):return round(t/1000,3) # Linux route4::stamp is microseconds.
    events=[]
    for i,(key,_,_) in win_events.items():
        event={"scope_ordinal":i,"status":"EXACT_COPY_NOT_OBSERVED_IN_BOUNDED_RTO_LEDGER",
               "windows_cover_copy":covers.get(i,"NOT_MEASURED")}
        if key in hits:
            j,f=hits[key]
            d=decisions[j]
            cohort=records[j]
            sampled_order=cohort.index(f)+1
            later=cohort[sampled_order:]
            whole=bool(d.finished and not stop["unresolved_within_cap"] and not stop["outside_observation_cap"])
            dup=[]
            for oi,r in old.get(j,[]):
                if oi<=i or r==f:continue
                relation=simultaneous_old(f,r)
                # The old copy can complete after UNA even if generated before.
                lclose=("NOT_MEASURED" if not d.finished else
                        "LINUX_COPY_AFTER_UNA_ADVANCE" if r.copied_at>d.finished else
                        "LINUX_COPY_BEFORE_UNA_ADVANCE" if r.copied_at<d.finished else "CLOCK_TIE")
                dup.append({"windows_scope_ordinal":oi,"local_copy_order":relation,
                            "local_copy_vs_una":lclose,
                            "observed_same_head_ordinal":cohort.index(r)+1,
                            "linux_copy_after_fill_copy_ms":ms(r.copied_at-f.copied_at)})
            event.update(status="EXACT_RTO_COPY_FILLED_WINDOWS_FRONTIER",decision_ordinal=j+1,
                         observed_same_head_ordinal=sampled_order,
                         observed_same_head_rows=len(cohort),
                         later_observed_same_head_attempts=len(later),
                         later_observed_same_head_copies=sum(r.copied for r in later),
                         later_observed_without_copy_proof=sum(not r.copied for r in later),
                         local_sparse_order_has_no_reported_cap_or_unresolved=whole,
                         linux_generation_to_submit_ms=ms(f.entered-f.generated),
                         linux_submit_to_copy_ms=ms(f.copied_at-f.entered),
                         linux_copy_to_una_advance_ms=ms(d.finished-f.copied_at) if d.finished else None,
                         old_same_decision_below_frontier=dup)
        events.append(event)
    return {**report,"status":"SCOPED_RETRY_ORDER" if any(
               a["status"]=="EXACT_RTO_COPY_FILLED_WINDOWS_FRONTIER" for a in events) else "NO_EXACT_RTO_FILL_JOIN",
            "ledger":stop,"events":events,
            "scope":"RETAINED_OLDEST_DECISION_AND_TARGET_TUPLE_SPARSE_TIMER_ONLY"}

def linux_records(private,llog):
    o=lines(private/"linux.origin.bin",8192)
    h=o[0].split()
    check(len(h)==4 and h[:2]==["R4O2","2"] and int(h[2])==len(o)-1<=5,"LINUX_DECISIONS")
    l=lines(private/"linux.frontier.bin",32768)
    magic,n,total=l[0].split()
    n,total=int(n),int(total)
    check(magic=="LFR1" and n==len(o)-1 and len(l)==total+1 and 0<=total<=32*n,"LINUX_FRONTIER_LAYOUT")
    check(re.findall(r"^WBD_M0_FRONTIER_LINUX_STOP decisions=(\d+) copied=(\d+) written=1\r?$",llog,re.M)
          ==[(str(n),str(total))],"LINUX_FRONTIER_STOP")
    decisions=[]
    known={}
    anchors={}
    def add(flow,gen,pn,seq,k,tv,te,kind):
        check(flow>0 and gen>0 and pn>0 and 0<k<=65535 and all(0<=v<=MASK for v in (seq,tv,te)),"LINUX_COPY_FIELDS")
        cd=known.setdefault((pn,seq,k,tv,te),{})
        cd.setdefault((flow,gen),set()).add(kind)
    for row in o[1:]:
        kind,flow,gen,head,span,when,pn,seq,k,tv,te,make,enter,leave,finish,una,*rr=map(int,row.split())
        check(flow>0 and kind in (1,2) and 0<span<HALF and len(rr)==24,"LINUX_DECISION_FIELDS")
        decisions.append(Decision(flow,gen,head,when,finish))
        if pn:
            check(make<=enter<=leave<=when and serial(head,seq)<k and serial(seq+k,head+span)<HALF,"LINUX_ORIGINAL_RANGE")
            add(flow,gen,pn,seq,k,tv,te,"FRESH_RECORDED")
        for i in range(0,24,6):
            rp,rs,rk,rt,rte,ra=rr[i:i+6]
            if rp:
                check(when<=ra and (not finish or ra<=finish) and serial(head,rs)<rk,"LINUX_RTO_RANGE")
                add(flow,gen,rp,rs,rk,rt,rte,"RTO_TAGGED")
                anchors[(len(decisions)-1,(rp,rs,rk,rt,rte))]=(ra,None)
    seen=set()
    counts={}
    kinds={1:"RTO_TAGGED",2:"FRESH_RECORDED",3:"COPY_KIND_UNCLASSIFIED"}
    for row in l[1:]:
        i,flow,gen,pn,seq,k,tv,te,at,kind=map(int,row.split())
        check(0<i<=n and kind in kinds and (i,pn) not in seen,"LINUX_FRONTIER_ROW")
        seen.add((i,pn));counts[i]=counts.get(i,0)+1
        flow0,gen0,head,when,finish=decisions[i-1]
        check((flow,gen)==(flow0,gen0) and when<=at and (not finish or at<=finish)
              and (serial(seq,head)<=1_048_576 or serial(head,seq)<k) and counts[i]<=32,
              "LINUX_FRONTIER_COPY_DECISION")
        add(flow,gen,pn,seq,k,tv,te,kinds[kind])
        if kind==1:
            anchor=(i-1,(pn,seq,k,tv,te))
            # Frontier and sparse submit timestamps follow one another, not
            # the same stamp call. Prefer exact sparse COPY anchor from R4O2.
            old=anchors.get(anchor,(None,None))[0]
            anchors[anchor]=(old,at)
    return known,total,decisions,anchors

def frontier_report(private,wlog,llog,rx,row):
    safe={"status":"NOT_MEASURED","reason":"INCOMPLETE_BUSINESS","cross_endpoint_clock":"NOT_USED",
          "missing_copy_or_source_is_not_packet_loss":True}
    if not (row.get("stop") and row.get("server",{}).get("stop") and row.get("normal_tcp300") and rx.get("rx_end")=="eof"):
        return safe
    try:
        scopes,rows=win_records(private,wlog)
    except (ValueError,AssertionError,OSError,IndexError,TypeError) as e:
        return {**safe,"reason":"WIN_FRONTIER_NOT_VERIFIED","failure_stage":str(e) if isinstance(e,Stage) else "WIN_SCOPE_OR_LEDGER_READ"}
    delivery={"status":"BOUNDED_LINUX_COPY_VERIFIED"}
    try:
        known,total,decisions,anchors=linux_records(private,llog)
        delivery["additional_actual_l4_copies"]=total
    except (ValueError,AssertionError,OSError,IndexError,TypeError) as e:
        known={}
        decisions,anchors=[],{}
        delivery={"status":"LINUX_COPY_NOT_VERIFIED","failure_stage":str(e) if isinstance(e,Stage) else "LINUX_SCOPE_OR_LEDGER_READ"}
    pulse=rx.get("app_gap_pulse",{})
    episodes=pulse.get("episodes",[])
    linked=len(scopes)==len(episodes)<=3 and pulse.get("status")==("PULSED" if episodes else "NO_STEADY_GAP")
    gaps=row["normal_tcp300"].get("receiver_gap_episodes_ge_5s",[])
    out=[]
    win_events={}
    for i,pn,seq,k,ts,tv,te,post,done in rows:
        if pn:win_events[i]=((pn,seq,k,tv,te),post,done)
        r={"scope_ordinal":i,"windows_owner":"EXACT_FILL_ADVANCED_RECEIVE_FRONTIER",
           "windows_source":"DIRECT_AUTHENTICATED_PN" if pn else "SOURCE_NOT_ATTESTED",
           "sender_join":"NOT_MEASURED","application_gap":"NO_UNIQUE_LONG_GAP_LINK"}
        if ts and known:
            if pn and len(known.get((pn,seq,k,tv,te),{}))==1:
                kinds=next(iter(known[(pn,seq,k,tv,te)].values()))
                r.update(sender_join="EXACT_DIRECT_PN_INNER_RANGE_TIMESTAMPS_ACTUAL_L4_COPY",send_classes=sorted(kinds))
            elif pn:
                r["sender_join"]="EXACT_DIRECT_PN_LINUX_NOT_OBSERVED"
            elif sum(len(v) for a,v in known.items() if a[1:]==(seq,k,tv,te))==1:
                r["sender_join"]="UNIQUE_HEADER_ONLY_PN_NOT_ATTESTED"
        # Latch permits at most one scope per actual high pulse. Counts must
        # agree to use ordinals, then the application receive time must exactly
        # match a real long gap ending on that same receive (same app clock).
        if linked:
            e=episodes[i-1];trigger=e.get("trigger_relative_s");recover=e.get("recovered_relative_s")
            if isinstance(trigger,(int,float)) and isinstance(recover,(int,float)):
                match=[g for g in gaps if not g["end_censored"] and g["resume_bytes"]>0
                       and g["start_s"]<=trigger<=recover and abs(g["end_s"]-recover)<.000001]
                if len(match)==1:r.update(application_gap="EXACT_APPLICATION_PULSE_RECOVERY",
                                           app_gap_s=round(match[0]["duration_s"],6))
        out.append(r)
    return {**safe,"status":"OWNER_ADVANCE_OBSERVED" if out else "NO_OBSERVED_OWNER_ADVANCE",
            "reason":"SCOPED_RECEIVE_FRONTIER","pulse_bindings_complete":linked,"windows_scopes":len(scopes),
            "owner_advances":len(out),"linked_long_application_gaps":sum(a["application_gap"]=="EXACT_APPLICATION_PULSE_RECOVERY" for a in out),
            "exact_native_copy_joins":sum(a["sender_join"]=="EXACT_DIRECT_PN_INNER_RANGE_TIMESTAMPS_ACTUAL_L4_COPY" for a in out),
            "linux_copy":delivery,"events":out,
            "linux_retry_order":retry_report(private,wlog,llog,scopes,win_events,decisions,anchors)}

def selftest():
    from io import BytesIO
    row={"stop":True,"server":{"stop":True},"normal_tcp300":{"receiver_gap_episodes_ge_5s":[
        {"start_s":20.0,"end_s":25.2,"duration_s":5.2,"end_censored":False,"resume_bytes":1335}]}}
    rx={"rx_end":"eof","app_gap_pulse":{"status":"PULSED","episodes":[
        {"trigger_relative_s":22.01,"recovered_relative_s":25.2}]}}
    class File:
        def __init__(self,b):self.b=b
        def open(self,_):return BytesIO(self.b)
    class Root:
        def __truediv__(self,n):
            if n not in files:raise FileNotFoundError
            return File(files[n])
    files={"win.frontier.bin":b"WFR1 1\n1 21 22 1000 999 5 1 51 52 1234 105 108 6000\n",
           "win.head-private":b"R4H2\n1 21 22 1000 100 425000100 107 0 0 owner_advanced\n",
           "linux.origin.bin":("R4O2 2 1 0\n"+" ".join(map(str, [2,9,13,980,16,100]+[0]*8+[900,1100]+[0]*24))+"\n").encode(),
           "linux.frontier.bin":b"LFR1 1 1\n1 9 13 1234 999 5 51 52 555 2\n"}
    wl=("WBD_M0_FRONTIER_WIN_STOP captured=1 written=1\n"
        "WBD_ROUTE4_POST_MULTI_SCOPE episodes=1 fec=0 dispatch=0 prefix=0 owner=0 private_written=1\n")
    ll="WBD_M0_FRONTIER_LINUX_STOP decisions=1 copied=1 written=1\n"
    got=frontier_report(Root(),wl,ll,rx,row)
    assert got["owner_advances"]==got["exact_native_copy_joins"]==got["linked_long_application_gaps"]==1
    assert got["events"][0]["send_classes"]==["FRESH_RECORDED"]
    file=files["win.frontier.bin"]
    files["win.frontier.bin"]=file.replace(b"52 1234 ",b"52 0 ")
    got=frontier_report(Root(),wl,ll,rx,row)
    assert got["owner_advances"]==1 and got["exact_native_copy_joins"]==0
    assert got["events"][0]["sender_join"]=="UNIQUE_HEADER_ONLY_PN_NOT_ATTESTED"
    del files["linux.frontier.bin"]
    got=frontier_report(Root(),wl,ll,rx,row)
    assert got["owner_advances"]==1 and got["linux_copy"]["status"]=="LINUX_COPY_NOT_VERIFIED"
    files["win.frontier.bin"]=file.replace(b"108 6000",b"108 1000")
    got=frontier_report(Root(),wl,ll,rx,row)
    assert got["status"]=="NOT_MEASURED" and got["failure_stage"]=="WIN_FRONTIER_OWNER_ADVANCE"
    print("M0_TRUE_FRONTIER_COLD_EXACT_HEADER_ONLY_WRONG_ADVANCE_GATES_PASS")
    # Exercise the real entry with sparse binary ABI, real Windows candidate
    # and COPY decoders, exact retained head, and separate local clocks.
    from m0_route4_postauth_fixture import HELD_MULTI_WIN
    from m0_down_ack_chain import ROW
    scope=(
        "R4H2\n1 21 22 1000 100 425000100 107 0 0 owner_advanced\n"
        "2 21 22 6000 200 425000200 280 0 1 app_resume\n")
    files.update({"win.frontier.bin":file,"win.head-private":scope.encode(),
                  "linux.frontier.bin":b"LFR1 1 0\n"})
    def orig(*known):
        padded=list(known)+[0]*(24-len(known))
        return ("R4O2 2 1 0\n"+" ".join(map(str,[2,9,13,1000,3,1000]+[0]*8+[9000,1100]+padded))+"\n").encode()
    files["linux.origin.bin"]=orig(1234,999,5,51,52,4000)
    def sparse(*values):
        return b"R4S1"+struct.pack("<I",len(values))+b"".join(R4S1_ROW.pack(*v) for v in values)
    f=(1,1234,3000,3900,4000,999,51,52,5,1,0,13)
    d=(2,5555,4300,4800,5000,999,61,62,5,1,0,13)
    n=(3,0,5200,5600,6000,999,71,72,5,0,0,13)
    def stop(g=3,r=3,c=2,u=0,o=0,x=0):
        return ("WBD_M0_FRONTIER_LINUX_STOP decisions=1 copied=0 written=1\n"
                f"WBD_ROUTE4_RTO_SPARSE_STOP generated={g} resolved={r} copied={c} unresolved={u} overflow={o} invalid={x} row_width=60\n")
    def below(pn=5555):
        return b"R4A2"+struct.pack("<I",1)+HELD_MULTI_WIN.pack(1,1,12,0,5,1,0,999,61,62,0,220,pn,14)
    key=bytes.fromhex("0a420002c0000202")+bytes((20,))+struct.pack(
        "!HHIIBBHHH",54393,5402,123,6000,0x50,0x10,1024,0,0)+bytes(43)
    ack_row=(6,1,1234,21,22,(1000<<32)|6000,108,609,710,700,9,key)
    files["win.acktx.bin"]=b"R4K1\1\5\0\0"+struct.pack("<I",1)+ROW.pack(*ack_row)
    files["win.bin"]=below()
    wlog=("WBD_M0_FRONTIER_WIN_STOP captured=1 written=1\n"
          "WBD_DOWN_APP_WAIT_EVENT_OPEN opened=1\n"
          "WBD_ROUTE4_POST_STORE rows=1 cap=24 overflow=0 invalid=0 written=1 row_width=48\n"
          "WBD_ROUTE4_POST_MULTI_SCOPE episodes=2 fec=1 dispatch=0 prefix=0 owner=0 private_written=1\n"
          "WBD_ROUTE4_WIN_ACK_STOP mode=5 generated=0 submitted=1 copied=1 uncertain=0 not_sent=0 written=1 row_width=160\n")
    def run(*values,log=None):
        files["linux.retry.bin"]=sparse(*values)
        return frontier_report(Root(),wlog,stop() if log is None else log,rx,row)["linux_retry_order"]
    good=run(f,d,n)
    e,=good["events"]
    old,=e["old_same_decision_below_frontier"]
    assert e["status"]=="EXACT_RTO_COPY_FILLED_WINDOWS_FRONTIER"
    assert e["observed_same_head_ordinal"]==1 and e["later_observed_same_head_attempts"]==2
    assert e["later_observed_same_head_copies"]==e["later_observed_without_copy_proof"]==1
    assert (e["linux_generation_to_submit_ms"],e["linux_submit_to_copy_ms"],e["linux_copy_to_una_advance_ms"])==(.9,.1,5.)
    assert e["windows_cover_copy"]=={"frontier_done_to_submit_ms":.501,"frontier_done_to_copy_ms":.602}
    assert old["local_copy_order"]=="OLD_DUPLICATE_GENERATED_AFTER_FILL_COPY"
    assert old["local_copy_vs_una"]=="LINUX_COPY_BEFORE_UNA_ADVANCE"
    late=(1,*d[1:2],2100,2300,2600,*d[5:])
    assert run(late,(2,*f[1:]),n)["events"][0]["old_same_decision_below_frontier"][0]["local_copy_order"]=="OLD_DUPLICATE_LINUX_COPY_BEFORE_FILL_COPY"
    for wrong in ((f[:5]+(9999,)+f[6:]),(f[:-1]+(14,)),(f[:6]+(9999,)+f[7:])):
        assert run(wrong,d,n)["status"]=="NO_EXACT_RTO_FILL_JOIN"
    out=run(f,d,n,log=stop(514,3,2,511,2))
    assert out["ledger"]["outside_observation_cap"]==2 and out["ledger"]["unresolved_within_cap"]==509
    assert not out["events"][0]["local_sparse_order_has_no_reported_cap_or_unresolved"]
    assert run(f,d,n,log=stop(x=1))["reason"]=="SPARSE_STOP_INVALID"
    assert run(log=stop(0,0,0,0,0))["ledger"]["status"]=="EMPTY"
    assert run(f,d,log=stop())["reason"]=="SPARSE_LAYOUT"
    print("M0_SPARSE_RETRY_COLD_ABI_NATIVE_COPY_ORDER_WRONG_ID_CAP_EMPTY_GATES_PASS")

if __name__=="__main__":selftest()
