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

# Two positive-only joins. Runtime metadata never leaves RUNNER_TEMP.
HELD_LINUX=struct.Struct("<QQQQQIIIHBBI")
HELD_CAP_LINUX=512
HELD_CAP_WINDOWS=8
HEAD_ENDS=("stop","expired","stale","prefix_rejected","owner_no_advance","owner_advanced")

def _bounded_rows(path,magic,spec,limit):
    with path.open("rb") as stream:
        b=stream.read(8+limit*spec.size+1)
    assert len(b)>=8 and b[:4]==magic,"wrong scoped ledger magic"
    n=int.from_bytes(b[4:8],"little")
    assert n<=limit and len(b)==8+n*spec.size,"wrong scoped ledger width/count"
    return list(spec.iter_unpack(memoryview(b)[8:]))

def _only(log,pattern):
    found=re.findall(pattern,log,re.M)
    assert len(found)==1,"missing or repeated scoped Stop receipt"
    return found[0]

def _held_join(linux,win,head):
    if head is None:return "INCONCLUSIVE_NO_HELD_HEAD",0
    _,_,frontier,start,expires,close,_=head
    end=min(expires,close)
    stages={}
    for r in win:
        stage=r[0]
        assert stage in (1,2,3,4) and stage not in stages and r[4]>0,"ambiguous or wrong scoped Win row"
        assert start<=r[9]<=end and ((frontier-r[5])&MASK)<r[4],"Win row outside exact held head"
        stages[stage]=r
    if not stages:return "INCONCLUSIVE_NO_ORIGINAL_AUTH_SOURCE",0
    assert list(stages)==list(range(1,len(stages)+1)),"missing or reordered Win stage"
    first=stages[1]
    key=first[5],first[4],first[6],first[7]
    assert all((r[5],r[4],r[6],r[7])==key and first[9]<=r[9] for r in stages.values()),"Win stage identity mismatch"
    assert all(a[9]<=b[9] for a,b in zip(win,win[1:])),"nonmonotonic Win stage"
    assert first[10]>0,"unconfirmed original authenticated PN"
    matches=[r for r in linux if r[9]==1 and r[1]==first[10]
             and (r[5],r[8],r[6],r[7])==key]
    if len(matches)!=1:return "INCONCLUSIVE_NO_UNIQUE_ACTUAL_COPY_AUTH_JOIN",0
    code=first[1]
    if code in range(11,18):
        assert len(stages)==1
        return "EXACT_AUTH_SOURCE_FEC_ERROR",1
    if code in (2,3,4):
        assert len(stages)==1
        return "EXACT_AUTH_SOURCE_NO_MATCHED_DIRECT_OUTPUT",1
    if code!=1:return "EXACT_AUTH_SOURCE_FEC_OUTPUT_AMBIGUOUS",1
    if 2 not in stages:return "EXACT_FEC_DIRECT_OUTPUT_DISPATCH_UNRESOLVED",1
    d=stages[2]
    assert d[1]==0 and (d[2],d[11])==(first[2],first[11]),"dispatch does not match exact direct block/source slot"
    if 3 not in stages:return "EXACT_DIRECT_DISPATCH_PREFIX_UNRESOLVED",1
    pre=stages[3]
    assert pre[1] in (0,1),"invalid actual prefix receipt"
    if pre[1]==0:
        assert 4 not in stages
        return "EXACT_WIN_PREFIX_REFUSED",1
    if 4 not in stages:return "EXACT_PREFIX_ACCEPTED_OWNER_UNRESOLVED",1
    o=stages[4]
    assert o[9]<=o[11]<=end,"owner completion outside held scope"
    if not o[1]&1:return "EXACT_OWNER_ENTERED_PROCESS_DATA_NOT_CALLED",1
    n0=o[10]&MASK;n1=o[10]>>32
    if (o[1]&48)==48 and n0==frontier and ((n0-key[0])&MASK)<key[1]<=((n1-key[0])&MASK)<(1<<31):
        return "EXACT_OWNER_ADVANCED_ACK_TX_UNMEASURED",1
    return "EXACT_OWNER_PROCESSED_WITHOUT_PROVED_HEAD_ADVANCE",1

def held_report(wlog,llog,private,row,tx,rx,*,multi=False,held300=False,app_gap=False):
    assert not app_gap or (held300 and multi)
    assert not held300 or multi
    seconds=300 if held300 else 180 if multi else 96
    assert row["status"]=="MEASURED_EXACT" and row["stop"] and row["server"]["stop"]
    assert row["route_cleanup"] and all(x.get("absent") for x in row["route_cleanup"])
    assert row["peer_drain"]["receipt_present"]
    assert (row["seconds"],row["rate_mbps"],row["loss_pct"],row["jitter_ms"],row["added_rtt_ms"],row["direction"],row["streams"])==(seconds,80,20,20,400,"down",1)
    assert tx["window_seconds"]==rx["window_seconds"]==seconds and tx["tx_shutdown_elapsed_s"]>=seconds-.02
    assert tx["rx_end"]==rx["rx_end"]=="eof" and not tx["errors"] and not rx["errors"]
    assert 0<tx["sent"]==rx["received"] and tx["tx_sha256"]==rx["rx_sha256"]
    assert re.fullmatch(r"[0-9a-f]{64}",rx["rx_sha256"])
    offered=tx["accepted_tx_per_second"];received=rx["rx_bytes_per_second"]
    assert len(offered)==len(received)==seconds and sum(offered)>0 and sum(received)>0
    q=row["witness_tail"]["qdiscs"]
    assert set(q)=={"eth0","l4router0"}
    for dev,c in q.items():
        b=row["netem_before"]["qdiscs"][dev]
        assert (c["handle"],c["options"])==(b["handle"],b["options"])
        assert c["options"]["delay"]=={"delay":.2,"jitter":.02,"correlation":.5}
        assert "loss-gemodel" in c["options"] and c["backlog"]==c["qlen"]==0
        assert 16<=row["netem_observed_drop_pct"][dev]<=24
    p2_source,p2_parity=map(int,_only(llog,r"^WBD_FEC_MAX_PIPELINE_STOP depth=2 source_copied=(\d+) repair_copied=(\d+)\b"))
    assert p2_source>0 and p2_parity>0
    xdp=[dict(re.findall(r"(\w+)=(\S+)",l)) for l in wlog.splitlines() if l.startswith("WBD_XDP_RX_STOP ")]
    assert xdp and all(x["dropped"]==x["truncated"]=="0" and x["stats_hr"]=="0x00000000" for x in xdp)
    xsk=[dict(re.findall(r"(\w+)=(\d+)",l)) for l in llog.splitlines() if l.startswith("WBD_M0_ARCH_L4_STOP ")]
    assert xsk and all(x["full"]==x["pending"]=="0" and x["published"]==x["completed"] for x in xsk)
    assert sum(int(x["published"]) for x in xsk)>0
    generated,resolved,copied,unresolved,overflow,invalid=map(int,_only(llog,
        r"^WBD_ROUTE4_RTO_SPARSE_STOP generated=(\d+) resolved=(\d+) copied=(\d+) unresolved=(\d+) overflow=(\d+) invalid=(\d+) row_width=60$"))
    assert generated==resolved<=HELD_CAP_LINUX and unresolved==overflow==invalid==0,"Linux sparse coverage incomplete"
    linux=_bounded_rows(private/"linux.retry.bin",b"R4S1",HELD_LINUX,HELD_CAP_LINUX)
    assert len(linux)==resolved and len({r[11] for r in linux})<=1,"Linux STOP table/generation mismatch"
    assert all(r[0]==i and 0<r[2]<=r[3]<=r[4] and r[8]>0 and r[10]==0
        and r[9] in (0,1) and bool(r[1])==bool(r[9]) and r[11]>0
        for i,r in enumerate(linux,1)),"Linux sparse owner/attempt receipt invalid"
    actual=[r[1] for r in linux if r[9]]
    assert len(actual)==len(set(actual))==copied,"Linux actual copied PN is not unique"

    safe={"scope":"WINDOWS_W1Q_WSL_LINUX_L4_COPY_FIXED6_P2_DOWN",
        "linux_rto_generated":generated,"linux_rto_copied":copied,
        "peer_eof_hash_and_stop_exact":True,"observation_loss_or_invalid":0,
        "ge_loss_pct":row["netem_observed_drop_pct"],"rtt_ms":400,"jitter_ms":20,
        "duration_s":seconds,"nominal_app_mbps":80,
        "whole_app_rx_mbps":rx["received"]*8/(seconds*1e6),"matched_bytes":rx["received"],
        "in_window_app_offered_mbps":sum(offered)*8/(seconds*1e6),
        "in_window_app_received_mbps":sum(received)*8/(seconds*1e6),
        "max_rx_gap_s":rx["max_full_window_rx_gap_s"],
        "max_steady_rx_gap_s":rx["max_steady_window_rx_gap_s"],
        "zero_seconds":received.count(0),"gaps_ge_1s":rx["rx_gaps_ge_1s"],
        "first_original":"NOT_ATTRIBUTED","cross_endpoint_clock":"NOT_USED_FOR_ABSENCE",
        "reverse_ack_submission":"NOT_MEASURED"}
    if held300:
        assert tx["drain_budget_s"]==rx["drain_budget_s"]==120
        bins=rx["rx_gap_episodes_ge_200ms"]
        safe.update(gaps_ge_5s=rx["rx_gaps_ge_5s"],gaps_ge_10s=rx["rx_gaps_ge_10s"],
                    steady_gaps_ge_5s=sum(x["steady_clipped_duration_s"]>=5 for x in bins),
                    steady_gaps_ge_10s=sum(x["steady_clipped_duration_s"]>=10 for x in bins),
                    receive_sha256=rx["rx_sha256"],drain_budget_s=120,
                    windows_watch_scope="FIRST_THREE_DWELL_QUALIFIED_HEADS_UP_TO_6S_AND_TWO_CANDIDATES_EACH",
                    linux_sparse_cap=HELD_CAP_LINUX)
    if app_gap:return {**safe,**read_app_gap(private,wlog,linux,rx["app_gap_pulse"])}
    if multi:return {**safe,**read_held_multi(private,wlog,linux)}
    latched,result,fec,disp,prefix,owner,written=_only(wlog,
        r"^WBD_ROUTE4_POST_HEAD_SCOPE latched=([01]) result=([a-z_]+) fec=([01]) dispatch=([01]) prefix=([01]) owner=([01]) private_written=([01])$")
    count=_only(wlog,r"^WBD_ROUTE4_POST_STORE rows=(\d+) cap=8 overflow=0 invalid=0 written=1 row_width=48$")
    win=_bounded_rows(private/"win.bin",b"R4A1",A,HELD_CAP_WINDOWS)
    assert int(count)==len(win) and list(map(int,(fec,disp,prefix,owner)))==[sum(r[0]==k for r in win) for k in (1,2,3,4)]
    head=None
    side=private/"win.head-private"
    if latched=="1":
        assert written=="1" and result in HEAD_ENDS
        with side.open("rb") as stream:rec=stream.read(257)
        assert len(rec)<=256
        m=re.fullmatch(rb"R4H1 (\d+) (\d+) (\d+) (\d+) (\d+) (\d+) ([a-z_]+)\r?\n?",rec)
        assert m and m[7].decode()==result,"Windows private head scope missing/invalid"
        gen,flow,frontier,start,expires,close=map(int,m.groups()[:6])
        assert gen>0 and flow>0 and frontier<=MASK and 0<start<=close and expires-start==6_000_000
        head=(gen,flow,frontier,start,expires,close,result)
    else:
        assert result=="not_latched" and written=="0" and not side.exists() and not win
    label,matched=_held_join(linux,win,head)
    return {**safe,"status":"DIAGNOSTIC_ONLY","classification":label,"exact_join_count":matched,
        "windows_latched":int(latched),"windows_close":result,
        "windows_stage_counts":list(map(int,(fec,disp,prefix,owner)))}

def held_selftest():
    l=(1,44,10,20,30,1000,7,8,100,1,0,2)
    f=(1,1,3,0,100,1000,7,8,0,110,44,1234)
    d=(2,0,3,0,100,1000,7,8,0,120,0,1234)
    a=(3,1,0,0,100,1000,7,8,0,130,0,0)
    o=(4,49,0,0,100,1000,7,8,0,140,1000|(1100<<32),150)
    h=(2,1,1000,100,6_000_100,150,"owner_advanced")
    assert HELD_LINUX.size==60 and A.size==48
    assert _held_join([l],[f,d,a,o],h)==("EXACT_OWNER_ADVANCED_ACK_TX_UNMEASURED",1)
    assert _held_join([l],[f,d],h)==("EXACT_DIRECT_DISPATCH_PREFIX_UNRESOLVED",1)
    assert _held_join([l],[f,d,(3,0,*a[2:])],h)==("EXACT_WIN_PREFIX_REFUSED",1)
    assert _held_join([l],[],h)==("INCONCLUSIVE_NO_ORIGINAL_AUTH_SOURCE",0)
    assert _held_join([l],[],None)==("INCONCLUSIVE_NO_HELD_HEAD",0)
    assert _held_join([(1,0,*l[2:9],0,0,2)],[f],h)==("INCONCLUSIVE_NO_UNIQUE_ACTUAL_COPY_AUTH_JOIN",0)
    assert _held_join([l,l],[f],h)==("INCONCLUSIVE_NO_UNIQUE_ACTUAL_COPY_AUTH_JOIN",0)
    assert _held_join([l],[(1,2,*f[2:])],h)==("EXACT_AUTH_SOURCE_NO_MATCHED_DIRECT_OUTPUT",1)
    print("HELD96 join contract: 8/8 scope/positive/negative cases")


# Multi-head receipt decoder; explicit ranges, never a join inferred by clock.
HELD_MULTI_WIN=struct.Struct("<BBBBHBBIIIIQQQ")
HELD_MULTI_CAP=24
HELD_MULTI_EPISODES=3
HELD_MULTI_CANDIDATES=2
HELD_MULTI_ENDS=("stop","expired","stale","owner_advanced")

def _covers_head(seq,span,frontier):
    return 0<=seq<=MASK and 0<span<(1<<31) and ((frontier-seq)&MASK)<span

def _qualify_multi_scopes(scopes,rows):
    assert 0<=len(scopes)<=HELD_MULTI_EPISODES and len(rows)<=HELD_MULTI_CAP,"multi held observe cap"
    last_end=0
    previous=None
    episodes=[]
    seen_pn=set()
    for j,ep in enumerate(scopes,1):
        ordinal,gen,flow,frontier,start,expire,close,beg,end,why=ep
        assert ordinal==j and gen>0 and flow>0 and 0<=frontier<=MASK
        assert 0<start<=close and expire-start==6_000_000 and why in HELD_MULTI_ENDS
        assert beg==last_end and beg<=end<=len(rows),"multi held scope row partition"
        if previous is not None:
            p=previous
            assert (gen,flow)==p[1:3] and p[6]<=start and 0<((frontier-p[3])&MASK)<(1<<31),"multi held episodes overlap or changed owner"
        seg=rows[beg:end];groups={}
        for wire in seg:
            candidate,reserved=wire[5:7]
            assert 1<=candidate<=HELD_MULTI_CANDIDATES and reserved==0,"invalid private candidate ordinal"
            # Integrate with the already proven single-attempt classifier:
            # candidate byte indexes the same retained actual Source/Vec.
            old=wire[:5]+wire[7:]
            assert len(old)==12
            groups.setdefault(candidate,[]).append(old)
        assert sorted(groups)==list(range(1,len(groups)+1))
        for rs in groups.values():
            assert [r[0] for r in rs]==list(range(1,len(rs)+1)),"candidate stage prefix not exact"
            pn=rs[0][10]
            assert pn>0 and pn not in seen_pn,"duplicate original authenticated PN in private scope"
            seen_pn.add(pn)
        episodes.append(((gen,flow,frontier,start,expire,close,why),groups))
        previous=ep
        last_end=end
    assert last_end==len(rows),"row without explicit owned episode"
    return episodes

def _handle_held_multi(linux,scopes,rows):
    episodes=_qualify_multi_scopes(scopes,rows)
    summary=[];joins=0
    for head,groups in episodes:
        eligible=[r for r in linux if _covers_head(r[5],r[8],head[2])]
        diagnostic={"close":head[-1],"windows_auth_candidates":len(groups),
                    "linux_rto_covering_head_generated":len(eligible),
                    "linux_rto_covering_head_copied":sum(r[9] for r in eligible),
                    "candidates":[],
                    "candidate_layer_counts_defined":bool(groups),
                    "later_windows_application_gap_link":"NOT_MEASURED"}
        for rs in groups.values():
            f=rs[0]
            full=f[5],f[4],f[6],f[7]
            seq_span=[r for r in eligible if (r[5],r[8])==full[:2]]
            header=[r for r in seq_span if (r[6],r[7])==full[2:]]
            copied_header=[r for r in header if r[9]]
            label,n=_held_join(linux,rs,head)
            cols={"classification":label,"exact_join_count":n,
                  "same_seq_span_generated":len(seq_span),"same_seq_span_copied":sum(r[9] for r in seq_span),
                  "same_full_inner_header_generated":len(header),
                  "same_full_inner_header_copied":len(copied_header),
                  "same_full_inner_header_different_copied_pn":sum(r[1]!=f[10] for r in copied_header),
                  "observed_stage_count":len(rs)}
            assert sum(r[1]==f[10] for r in copied_header)==n,"copy/auth exact PN not unique"
            diagnostic["candidates"].append(cols)
            joins+=n
        if not groups:
            diagnostic["classification"]="INCONCLUSIVE_NO_ORIGINAL_AUTH_SOURCE"
            diagnostic["same_seq_span_or_pn"]="UNDEFINED_NO_WINDOWS_AUTH"
        summary.append(diagnostic)
    return {"status":"DIAGNOSTIC_ONLY",
            "classification":"HAS_EXACT_POSITIVE" if joins else "INCONCLUSIVE_NO_EXACT_JOIN" if summary else "INCONCLUSIVE_NO_HELD_HEAD",
            "exact_join_count":joins,"windows_episodes":len(summary),"episodes":summary,
            "first_original":"NOT_ATTRIBUTED","absence":"NOT_EVIDENCE_OF_LOSS",
            "reverse_ack_submission":"NOT_MEASURED"}

def read_held_multi(private,wlog,linux):
    n,f,d,p,o,wrote=map(int,_only(wlog,
        r"^WBD_ROUTE4_POST_MULTI_SCOPE episodes=(\d+) fec=(\d+) dispatch=(\d+) prefix=(\d+) owner=(\d+) private_written=([01])$"))
    declared=int(_only(wlog,r"^WBD_ROUTE4_POST_STORE rows=(\d+) cap=24 overflow=0 invalid=0 written=1 row_width=48$"))
    rows=_bounded_rows(private/"win.bin",b"R4A2",HELD_MULTI_WIN,HELD_MULTI_CAP)
    assert len(rows)==declared and [f,d,p,o]==[sum(r[0]==k for r in rows) for k in (1,2,3,4)]
    side=private/"win.head-private";scopes=[]
    if wrote:
        with side.open("rb") as stream:raw=stream.read(1025)
        assert len(raw)<=1024
        lines=raw.decode("ascii").splitlines()
        assert lines and lines[0]=="R4H2"
        for line in lines[1:]:
            parts=line.split()
            assert len(parts)==10 and all(part.isdecimal() for part in parts[:-1])
            scopes.append((*map(int,parts[:-1]),parts[-1]))
    else:assert not side.exists() and not rows and n==0
    assert len(scopes)==n
    return _handle_held_multi(linux,scopes,rows)


def _gap_category(frontier,seq,span):
    d=(frontier-seq)&MASK
    if 0<span<=0xffff and d<span:return 2
    if 0<span<=0xffff and span<=d<(1<<31):return 1
    return 0

def _joined_app_gap(rows,linux,frontier,start,close):
    groups={}
    for wire in rows:
        ordinal,reserved=wire[5:7]
        assert ordinal in (1,2) and reserved==0
        stage=wire[:5]+wire[7:]
        assert start<=stage[9]<=close
        groups.setdefault(ordinal,[]).append(stage)
    out={}
    keys=set()
    for index,stages in groups.items():
        assert [x[0] for x in stages]==list(range(1,len(stages)+1))
        fec=stages[0];key=(fec[5],fec[4],fec[6],fec[7])
        assert _gap_category(frontier,key[0],key[1])==index
        assert fec[10]>0 and fec[10] not in keys
        keys.add(fec[10])
        assert all((x[5],x[4],x[6],x[7])==key for x in stages)
        assert [s[9] for s in stages]==sorted(s[9] for s in stages)
        match=sum((l[1],l[5],l[8],l[6],l[7])==(fec[10],*key) for l in linux if l[9])
        assert match<=1
        disp=None
        if len(stages)>=2:
            assert fec[1]==1 and stages[1][1]==0 and stages[1][2]==fec[2] and stages[1][11]==fec[11]
        if len(stages)>=3:
            assert stages[2][1] in (0,1)
        if len(stages)==4:
            owner=stages[3];before=owner[10]&MASK;after=owner[10]>>32
            assert stages[2][1]==1 and owner[1]&0x30==0x30 and before==frontier and owner[9]<=owner[11]<=close
            disp={"process_data_entered":bool(owner[1]&1),
                  "rcv_nxt_advanced":0<((after-before)&MASK)<(1<<31)}
        out["below_receive_frontier" if index==1 else "covers_receive_frontier"]={
            "fec_result":{1:"DIRECT_ORIGINAL",2:"NO_OUTPUT",3:"OTHER_OUTPUT",4:"RECOVERED_NOT_ORIGINAL",5:"MISMATCH_OR_MULTIPLE",11:"AUTHORIZATION",12:"STOPPED",13:"INVALID",14:"CAPACITY",15:"REPLAY_OR_AUTHENTICATION",16:"CONFLICTING_BLOCK",17:"CODEC"}[fec[1]],
            "direct_dispatch_observed":len(stages)>=2,
            "native_inbox_accepted":bool(stages[2][1]) if len(stages)>=3 else None,
            "owner":disp,"exact_linux_rto_copy_match":match}
    return out

def read_app_gap(private,wlog,linux,pulse):
    _only(wlog,r"^WBD_DOWN_APP_WAIT_EVENT_OPEN opened=1\r?$")
    n,f,d,p,o,wrote=map(int,_only(wlog,
        r"^WBD_ROUTE4_POST_MULTI_SCOPE episodes=(\d+) fec=(\d+) dispatch=(\d+) prefix=(\d+) owner=(\d+) private_written=([01])\r?$"))
    assert n in (0,1) and n==wrote
    declared=int(_only(wlog,r"^WBD_ROUTE4_POST_STORE rows=(\d+) cap=8 overflow=0 invalid=0 written=1 row_width=48\r?$"))
    rows=_bounded_rows(private/"win.bin",b"R4A2",HELD_MULTI_WIN,8)
    assert len(rows)==declared and [f,d,p,o]==[sum(r[0]==k for r in rows) for k in (1,2,3,4)]
    trigger=pulse["trigger_relative_s"];resume=pulse["recovered_relative_s"]
    assert pulse["status"] in ("PULSED","NO_STEADY_GAP")
    assert (pulse["status"]=="PULSED")== (trigger is not None)
    if trigger is not None:assert 10<=trigger<295 and (resume is None or resume>=trigger)
    side=private/"win.head-private"
    candidates={};why=None
    if n:
        assert trigger is not None
        with side.open("rb") as stream:raw=stream.read(1025)
        assert len(raw)<=1024
        magic,row=raw.decode("ascii").splitlines()
        e,g,flow,frontier,start,expire,close,first,last,why=row.split()
        assert magic=="R4H2" and all(x.isdecimal() for x in (e,g,flow,frontier,start,expire,close,first,last))
        assert int(e)==1 and int(g)>0 and int(flow)>0 and int(first)==0 and int(last)==declared
        assert 0<int(start)<=int(close)<=int(expire) and int(expire)-int(start)==6_000_000
        assert why in ("stop","expired","stale","owner_advanced","app_resume")
        candidates=_joined_app_gap(rows,linux,int(frontier),int(start),int(close))
    else:assert not rows and not side.exists()
    joins=sum(x["exact_linux_rto_copy_match"] for x in candidates.values())
    return {"status":"DIAGNOSTIC_ONLY","windows_watch_scope":"ONE_APPLICATION_PULSE_AT_MOST_SIX_SECONDS_TWO_DISTINCT_CATEGORIES",
            "classification":"HAS_EXACT_POSITIVE" if joins else "INCONCLUSIVE_NO_STEADY_GAP" if trigger is None
            else "INCONCLUSIVE_PULSE_WITHOUT_OWNER_SCOPE" if not n else "INCONCLUSIVE_NO_EXACT_JOIN",
            "app_gap_pulse":pulse,"scope_close":why,"windows_episodes":n,"candidates":candidates,
            "exact_join_count":joins,"absence":"NOT_EVIDENCE_OF_LOSS","reverse_ack_submission":"NOT_MEASURED"}

def app_gap_selftest():
    # Positive old source: original auth, direct handoff, actual inbox prefix, owner no advance.
    # Candidate 2 independently covers the frontier; wrong PN cannot credit an exact TX match.
    def line(stage,code,i,seq,n,pn=0,block=0,owner_at=0,ended=0):
        return (stage,code,0,0,n,i,0,seq,9,10,0,100+stage,owner_at or pn,ended or block)
    w=[line(1,1,1,990,10,321,8),line(2,0,1,990,10,0,8),
       line(3,1,1,990,10),line(4,48,1,990,10,owner_at=1000|(1000<<32),ended=105),
       line(1,2,2,997,7,322,8)]
    l=[(1,321,90,91,92,990,9,10,10,1,0,1)]
    d=_joined_app_gap(w,l,1000,100,110)
    assert d["below_receive_frontier"]["exact_linux_rto_copy_match"]==1
    assert d["below_receive_frontier"]["owner"]=={"process_data_entered":False,"rcv_nxt_advanced":False}
    assert d["covers_receive_frontier"]["fec_result"]=="NO_OUTPUT"
    alt=[(1,500,90,91,92,990,9,10,10,1,0,1)]
    assert _joined_app_gap(w,alt,1000,100,110)["below_receive_frontier"]["exact_linux_rto_copy_match"]==0
    assert _gap_category(0,0xffffffff,1)==1 and _gap_category(0,0xffffffff,2)==2
    try:_joined_app_gap([line(1,1,1,1001,10,321,8)],l,1000,100,110)
    except AssertionError:pass
    else:raise AssertionError("future range incorrectly credited as below head")
    print("DOWN_APP_GAP_COLD exact below/cover, alternate PN, wrap and future-range negative")


def held_multi_selftest():
    # Record RTO1 starts just before the armed frontier and covers it across wrap.
    # Its exact header/PN must not be borrowed by a different candidate.
    a=(1,501,10,20,30,0xfffffff4,7,8,20,1,0,5)
    b=(2,502,11,21,31,0xfffffff4,7,8,20,1,0,5)
    c=(3,0,12,22,32,0xfffffff4,7,8,20,0,0,5)
    d=(4,503,13,23,33,1000,9,10,100,1,0,5)
    ep1=(1,5,6,1,100,6_000_100,170,0,5,"owner_advanced")
    ep2=(2,5,6,1000,220,6_000_220,300,5,5,"stale")
    # Interleave two originals with identical complete inner headers; only
    # candidate 2 has the copied RTO PN. Candidate 1 has explicit no direct output.
    f1=(1,2,3,0,20,1,0,0xfffffff4,7,8,0,110,500,901)
    f2=(1,1,3,0,20,2,0,0xfffffff4,7,8,0,120,502,903)
    d2=(2,0,3,0,20,2,0,0xfffffff4,7,8,0,140,0,903)
    p2=(3,1,0,0,20,2,0,0xfffffff4,7,8,0,155,0,0)
    o2=(4,49,0,0,20,2,0,0xfffffff4,7,8,0,160,1|(8<<32),170)
    assert HELD_MULTI_WIN.size==48
    rows=[f1,f2,d2,p2,o2];linux=[a,b,c,d]
    out=_handle_held_multi(linux,[ep1,ep2],rows)
    assert out["exact_join_count"]==1 and out["windows_episodes"]==2
    e1,e2=out["episodes"];r1,r2=e1["candidates"]
    assert e1["linux_rto_covering_head_generated"]==3 and e1["linux_rto_covering_head_copied"]==2
    assert r1["same_full_inner_header_different_copied_pn"]==2 and r1["exact_join_count"]==0
    assert r2["classification"]=="EXACT_OWNER_ADVANCED_ACK_TX_UNMEASURED" and r2["same_full_inner_header_different_copied_pn"]==1
    refused=_handle_held_multi(linux,[(1,5,6,1,100,6_000_100,170,0,4,"stale")],[f1,f2,d2,(3,0,*p2[2:])])
    assert refused["episodes"][0]["candidates"][1]["classification"]=="EXACT_WIN_PREFIX_REFUSED"
    assert e2["same_seq_span_or_pn"]=="UNDEFINED_NO_WINDOWS_AUTH" and e2["linux_rto_covering_head_copied"]==1
    def rejected(fn):
        try:fn()
        except AssertionError:return True
        return False
    assert rejected(lambda:_handle_held_multi(linux,[ep1,(*ep2[:7],3,*ep2[8:])],rows))
    assert rejected(lambda:_handle_held_multi(linux,[ep1,(2,5,6,1,*ep2[4:])],rows))
    assert rejected(lambda:_handle_held_multi(linux,[ep1,(2,5,7,*ep2[3:])],rows))
    assert rejected(lambda:_handle_held_multi(linux,[ep1,(2,5,6,1000,160,6_000_160,300,5,5,"stale")],rows))
    assert not ({"frontier","pn","seq","gen","flow","tsval","tsecr"} & set(r2))
    print("multi held-head: exact positive, different PN negative, wrap, no auth, 4 identity/scope negatives")

if __name__=="__main__":
    import sys
    mode=sys.argv[1:]
    if mode==["held96-selftest"]:held_selftest()
    elif mode==["held-multi-selftest"]:held_multi_selftest()
    elif mode==["app-gap-selftest"]:app_gap_selftest()
    else:raise SystemExit("select one scoped local observation selftest")
