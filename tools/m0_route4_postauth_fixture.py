"""Bounded read-only same-frame FEC/owner receipt for one lab TCP flow."""
import re
import struct
from collections import Counter,defaultdict

CAP=1<<19
P=struct.Struct("<QIIHHBB2xQQII")
E=struct.Struct("<IHBxIIQ")
A=struct.Struct("<BBBBH2xIIIIQQQ")
MASK=(1<<32)-1

def rows(path,magic,spec):
    b=path.read_bytes()
    assert b[:4]==magic and len(b)>=8
    n=int.from_bytes(b[4:8],"little")
    assert 0<=n<CAP and len(b)==8+n*spec.size
    return list(spec.iter_unpack(memoryview(b)[8:]))

def post_report(wlog,llog,win,post,linux,row,tx,rx):
    assert tx["window_seconds"]==rx["window_seconds"]==96 and row["peer_drain"]["receipt_present"]
    assert tx["rx_end"]==rx["rx_end"]=="eof" and 0<tx["sent"]==rx["received"] and tx["tx_sha256"]==rx["rx_sha256"]
    assert (row["loss_pct"],row["jitter_ms"],row["added_rtt_ms"])==(20,20,400)
    q=row["witness_tail"]["qdiscs"]
    assert set(q)=={"eth0","l4router0"}
    for dev,c in q.items():
        b=row["netem_before"]["qdiscs"][dev]
        assert (c["handle"],c["options"])==(b["handle"],b["options"])
        assert c["options"]["delay"]=={"delay":.2,"jitter":.02,"correlation":.5}
        assert "loss-gemodel" in c["options"] and c["backlog"]==c["qlen"]==0
        assert 16<=row["netem_observed_drop_pct"][dev]<=24
    plan=row["witness_plan"];token=plan["token"]
    assert re.fullmatch(r"[0-9]+:[1-3]",token)
    offset=(38,28,54)[int(token[-1])-1]
    assert tx["pressure_window_s"]==rx["pressure_window_s"]==[offset,offset+12]
    wa=rx["witness_clock_ns"][1]//1000;la=tx["witness_clock_ns"][1]//1000
    assert abs(wa-plan["app_anchor_us"])<=20_000
    assert plan["win_us"]==[plan["app_anchor_us"]+(offset-2)*1_000_000,
                             plan["app_anchor_us"]+(offset+14)*1_000_000]
    anchors=row["witness_clock_offsets"]
    assert len(anchors)==2 and all(0<=b-a<=250_000_000 for a,b in anchors)
    dlo=(min(a for a,_ in anchors)-100_000_000)//1000
    dhi=(max(b for _,b in anchors)+100_000_000+999)//1000
    assert dhi-dlo<=400_000
    time={}; totals={}
    wp=rows(win,b"R4P2",P);lp=rows(linux,b"R4P2",P)
    for role,log,pathdata in (("windows",wlog,wp),("linux",llog,lp)):
        [clock]=re.findall(rf"^WBD_ROUTE4_WITNESS_CLOCK role={role} start_us=(\d+) stop_us=(\d+) wall_error_us=(\d+) emissions=(\d+)$",log,re.M)
        [winmark]=re.findall(rf"^WBD_ROUTE4_ACTIVE_WINDOW role={role} token={re.escape(token)} lo_us=(\d+) hi_us=(\d+) loaded_us=(\d+) rto_all=(\d+) rto_captured=(\d+)$",log,re.M)
        begin,end,err,em=map(int,clock)
        lo,hi,loaded,n,inside=map(int,winmark)
        assert [lo,hi]==plan["win_us" if role=="windows" else "guest_us"]
        assert begin<=loaded<=lo-300_000<lo<hi<end and hi-lo==16_000_000 and 0<=err<=50_000 and 0<=inside<=n
        [declared]=re.findall(rf"^WBD_ROUTE4_STOP role={role} host=\S+ retained=(\d+) overflow=0 invalid=0 unresolved=0 fec_recovered=\d+ fec_decoder_rejects=\d+$",log,re.M)
        assert int(declared)==len(pathdata)
        assert all(lo<=p[7]<hi and p[7]<=p[8]<=end for p in pathdata)
        if role=="linux":assert all(p[0] and p[4] and p[5:7]==(1,1) and p[8]<hi for p in pathdata)
        time[role]=(lo,hi,max(err,10_000))
        totals[role]=(n,inside,em)
    assert totals["windows"]==(0,0,0)
    win_lo,win_hi,werr=time["windows"];lin_lo,lin_hi,lerr=time["linux"]
    lo=max(wa+dhi+offset*1_000_000,la+offset*1_000_000,win_lo+dhi+werr,lin_lo+lerr)
    hi=min(wa+dlo+(offset+12)*1_000_000,la+(offset+12)*1_000_000,win_hi+dlo-werr,lin_hi-lerr)
    assert hi-lo>=10_000_000
    a=rows(post,b"R4A1",A)
    [postn]=re.findall(r"^WBD_ROUTE4_POST_STORE rows=(\d+) cap=524288 overflow=0 invalid=0 written=1 row_width=48$",wlog,re.M)
    assert len(a)==int(postn)
    assert all(r[0] in (1,2,3,4) and r[4] and win_lo<=r[9]<win_hi for r in a)
    em=rows(linux.with_suffix(".emission.bin"),b"R4E1",E)
    assert len(em)==totals["linux"][2] and sum(x[2]==2 for x in em)==totals["linux"][1]
    assert all(x[2] in (1,2) and lin_lo<=x[5]<lin_hi for x in em)
    aa=defaultdict(list);tp=defaultdict(list);rr=defaultdict(list);oo=defaultdict(list);wl=defaultdict(list)
    for ar in a:aa[ar[5],ar[4],ar[6],ar[7],ar[0]].append(ar)
    for tr in lp:tp[tr[2],tr[4],tr[9],tr[10]].append(tr)
    for z,l,why,v,e,t in em:(rr if why==2 else oo)[z,l,v,e].append(t)
    for w in wp:wl[w[1],w[3]].append(w)
    if a:assert any(x[0]==1 for x in a) and any(w[5]==1 for w in wp)
    def contained(a,b):
        return lo<=a+dlo-werr and b+dhi+werr<=hi-500_000
    def trace(key,rt):
        e=oo[key];p=tp[key]
        if len(rt)!=1 or len(e)!=1 or len(p)!=1:return "UNRESOLVED_EMISSION_OR_COPY",{}
        [p]=p
        if not lo<=rt[0]<=e[0]<=p[7]<=p[8]<=hi-500_000:return "OUTSIDE_GUARDED_WINDOW",{}
        w=wl[p[1],p[3]]
        if len(w)!=1 or w[0][5]!=1 or w[0][0]!=p[0] or (w[0][2],w[0][4])!=key[:2]:
            return "WINDOWS_ORIGINAL_AUTH_NOT_PROVED",{}
        [w]=w
        b=aa[(*key,1)]
        proof={"inner":key,"pn":p[0],"rto_guest_us":rt[0],"copy_guest_us":p[7:9],"auth_windows_us":w[7:9]}
        if len(b)!=1 or b[0][10]!=p[0] or not w[7]<=b[0][9]<=w[8] or not contained(w[7],w[8]):
            return "FEC_ASSOCIATION_INCOMPLETE_OR_AMBIGUOUS",proof
        [b]=b
        proof.update(fec_result=b[1],block=b[11],index=b[2])
        if b[1] in (2,3,4):
            return "FEC_OK_NO_MATCHED_DIRECT_OUTPUT",proof
        if b[1] in range(11,18):
            return "EXACT_FEC_ERROR",proof
        if b[1]!=1:return "FEC_MATCH_AMBIGUOUS",proof
        dis,pre,own=(aa[(*key,k)] for k in (2,3,4))
        if len(dis)!=1 or (dis[0][1],dis[0][2],dis[0][11])!=(0,b[2],b[11]) or not w[8]<=dis[0][9]:
            return "DIRECT_RETURNED_DISPATCH_UNRESOLVED",proof
        if len(pre)!=1 or not dis[0][9]<=pre[0][9] or not contained(dis[0][9],pre[0][9]):
            return "DIRECT_DISPATCHED_PREFIX_UNRESOLVED",proof
        proof["prefix_accepted"]=bool(pre[0][1])
        if pre[0][1]==0:return "EXACT_WIN_PREFIX_REFUSED",proof
        if pre[0][1]!=1 or len(own)!=1 or not pre[0][9]<=own[0][9]<=own[0][11] or not contained(own[0][9],own[0][11]):
            return "EXACT_PREFIX_ACCEPTED_OWNER_UNRESOLVED",proof
        [o]=own
        n0=o[10]&MASK;n1=o[10]>>32
        proof.update(owner_before_nxt=n0 if o[1]&16 else None,owner_after_nxt=n1 if o[1]&32 else None,
                     process_data=bool(o[1]&1),delayed_ack=bool(o[1]&2),sack_tail=bool(o[1]&4),
                     last_ack_queued=o[8] if o[1]&8 else None,sack_pending=o[3])
        if not o[1]&1:return "EXACT_OWNER_ENTERED_PROCESS_DATA_NOT_CALLED",proof
        if (o[1]&48)==48 and ((n0-key[0])&MASK)<key[1]<=((n1-key[0])&MASK)<(1<<31):
            return "EXACT_OWNER_ADVANCED_ACK_TX_UNMEASURED",proof
        return "EXACT_OWNER_PROCESSED_WITHOUT_PROVED_HEAD_ADVANCE",proof
    tally=Counter();witnesses=[]
    for k,ones in rr.items():
        label,p=trace(k,ones)
        tally[label]+=1
        if p and len(witnesses)<16:witnesses.append({"classification":label,**p})
    return {"status":"DIAGNOSTIC_ONLY","guard_guest_us":[lo,hi],"rto_total":totals["linux"][0],
        "rto_captured":totals["linux"][1],"classification":dict(tally),"witnesses":witnesses,
        "stage_counts":dict(Counter(x[0] for x in a)),"absence_not_failure":True,
        "first_original":"NOT_ATTRIBUTED","reverse_ack_submission":"NOT_MEASURED"}
