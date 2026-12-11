"""Cold private ledger join for a real receive frontier, not an arrival guess."""
import re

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
        out.append((i,pn,seq,k,ts,tv,te))
    return s,out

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
    def add(flow,gen,pn,seq,k,tv,te,kind):
        check(flow>0 and gen>0 and pn>0 and 0<k<=65535 and all(0<=v<=MASK for v in (seq,tv,te)),"LINUX_COPY_FIELDS")
        cd=known.setdefault((pn,seq,k,tv,te),{})
        cd.setdefault((flow,gen),set()).add(kind)
    for row in o[1:]:
        kind,flow,gen,head,span,when,pn,seq,k,tv,te,make,enter,leave,finish,una,*rr=map(int,row.split())
        check(flow>0 and kind in (1,2) and 0<span<HALF and len(rr)==24,"LINUX_DECISION_FIELDS")
        decisions.append((flow,gen,head,when,finish))
        if pn:
            check(make<=enter<=leave<=when and serial(head,seq)<k and serial(seq+k,head+span)<HALF,"LINUX_ORIGINAL_RANGE")
            add(flow,gen,pn,seq,k,tv,te,"FRESH_RECORDED")
        for i in range(0,24,6):
            rp,rs,rk,rt,rte,ra=rr[i:i+6]
            if rp:
                check(when<=ra and (not finish or ra<=finish) and serial(head,rs)<rk,"LINUX_RTO_RANGE")
                add(flow,gen,rp,rs,rk,rt,rte,"RTO_TAGGED")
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
    return known,total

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
        known,total=linux_records(private,llog)
        delivery["additional_actual_l4_copies"]=total
    except (ValueError,AssertionError,OSError,IndexError,TypeError) as e:
        known={}
        delivery={"status":"LINUX_COPY_NOT_VERIFIED","failure_stage":str(e) if isinstance(e,Stage) else "LINUX_SCOPE_OR_LEDGER_READ"}
    pulse=rx.get("app_gap_pulse",{})
    episodes=pulse.get("episodes",[])
    linked=len(scopes)==len(episodes)<=3 and pulse.get("status")==("PULSED" if episodes else "NO_STEADY_GAP")
    gaps=row["normal_tcp300"].get("receiver_gap_episodes_ge_5s",[])
    out=[]
    for i,pn,seq,k,ts,tv,te in rows:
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
            "linux_copy":delivery,"events":out}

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

if __name__=="__main__":selftest()
