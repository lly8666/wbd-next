"""Fail-closed, runner-private positive source DATA through actual owner and return ACK."""
import re
from m0_down_ack_chain import (ack,at_least,read_bounds,validate_windows,validate_linux,disposition)
from m0_route4_postauth_fixture import (_bounded_rows,_qualify_multi_scopes,_held_join,HELD_MULTI_WIN,HELD_MULTI_CAP)
MASK=(1<<32)-1
H=1<<31
def need(b,msg):
    if not b:raise ValueError(msg)
def small(p,size):
    with p.open("rb") as f:b=f.read(size+1)
    need(len(b)<=size,"ORIGINAL_PRIVATE_LEDGER_LIMIT")
    return b.decode("ascii").splitlines()
def original(path,mode):
    lines=small(path,2048)
    header=lines[0].split()
    need(len(header)==4 and header[0]=="R4O1" and header[1]==str(mode),"ORIGINAL_LEDGER_TYPE")
    count,unretained=map(int,header[2:])
    need(count==len(lines)-1 and count<=(8 if mode==1 else 2),"ORIGINAL_LEDGER_COUNT")
    data=[tuple(map(int,l.split())) for l in lines[1:]]
    need(all(len(x)==14 for x in data),"ORIGINAL_ROW_WIDTH")
    rows=[]
    for n,r in enumerate(data,1):
        kind,flow,gen,seq,span,when,pn,orig,num,tv,te,make,enter,leave=r
        need(kind==0 if mode==1 else kind in (1,2),"ORIGINAL_REAL_DECISION")
        need(flow>0 and 0<span<H and pn>0 and gen>0 and 0<num<H and (seq-orig)&MASK<num
             and ((orig+num-seq-span)&MASK)<H and 0<=make<=enter<=leave<=when,"ORIGINAL_TRUE_COPY")
        rows.append((n,pn,make,enter,leave,orig,tv,te,num,1,gen))
    need(len({r[1] for r in rows})==len(rows),"ORIGINAL_UNIQUE_PN")
    return rows,unretained
def scope_groups(private):
    wire=_bounded_rows(private/"win.bin",b"R4A2",HELD_MULTI_WIN,HELD_MULTI_CAP)
    lines=small(private/"win.head-private",1024)
    need(lines[0]=="R4H2","ORIGINAL_HEAD_LEDGER")
    scopes=[]
    for line in lines[1:]:
        parts=line.split()
        need(len(parts)==10 and all(p.isdecimal() for p in parts[:-1]),"ORIGINAL_SCOPE_METADATA")
        scopes.append((*map(int,parts[:-1]),parts[-1]))
    return _qualify_multi_scopes(scopes,wire)
def report(private,mode,wlog,llog,ordinary_submit=False):
    import json,os
    from collections import Counter
    from m0_down_ack_chain import DIRECT,INBOX,OWNER,classify_ordinary_submit
    need(mode=="calibration" and ordinary_submit,"ORIGINAL_POSITIVE_MODE")
    src,ev=original(private/"linux.origin.bin",1)
    sparse=os.environ.get("WBD_ORIGINAL_CAL_SPARSE_WRITES")=="1"
    all_src=len(src)
    if sparse:src=[r for r in src if r[8]==421]
    windows=scope_groups(private)
    rolling=os.environ.get("WBD_ORIGINAL_CAL_ROLLING_ARM") in ("B","C")
    a=read_bounds(private/"win.acktx.bin",1,3,4)
    b=read_bounds(private/"linux.ackrx.bin",2,2,16)
    need(bool(re.search(r"^WBD_M0_ORIGINAL_DATA_STOP mode=1 records=[1-8] unretained=\d+ written=1\r?$",llog,re.M))
         and bool(re.search(r"^WBD_ROUTE4_ACK_RX_STOP mode=2 scopes=0 auth=\d+ output_ok=1\r?$",llog,re.M))
         and bool(re.search(r"^WBD_ROUTE4_POST_STORE rows=\d+ cap=24 overflow=0 invalid=0 written=1 row_width=48\r?$",wlog,re.M)),
         "ORIGINAL_RUNTIME_STOP_RECEIPTS")
    m=re.findall(r"^WBD_ROUTE4_WIN_ACK_STOP mode=3 generated=0 submitted=(\d+) copied=(\d+) uncertain=0 not_sent=0 written=1 row_width=160\r?$",wlog,re.M)
    need(m==[(str(len(a)),str(len(a)))],"ORIGINAL_CAL_WIN_ACK_STOP_COUNTS")
    # Retain all exact fields and old source-only written-prefix checks.
    classify_ordinary_submit(a,b)
    proofs=[]
    rolling_proofs=[]
    forward_bins=Counter()
    for ordinal,(head,groups) in enumerate(windows,1):
        for stages in groups.values():
            if not stages:continue
            forward_bins["windows_candidates"]+=1
            if sparse and stages[0][4]!=421:continue
            forward_bins["windows_at_selected_span"]+=1
            forward_bins["windows_complete_stage_set"]+=int(len(stages)==4)
            v,n=_held_join(src,stages,head)
            forward_bins[v]+=1
            if len(stages)!=4:continue
            if n!=1 or v!="EXACT_OWNER_ADVANCED_ACK_TX_UNMEASURED":continue
            f=stages[0];o=stages[3];end=(f[5]+f[4])&MASK
            proofs.append((head[0],o[11],end))
            if rolling:
                linux=next(l for l in src if l[1]==f[10] and (l[5],l[8],l[6],l[7])==(f[5],f[4],f[6],f[7]))
                rolling_proofs.append((ordinal,head,f[10],f[5],end,linux[10],o[11]))
    linux_fields=[validate_linux(l,2) for l in b]
    counts=dict(win_rows=len(a),linux_rows=len(b),true_source_copy_and_win_owner_advanced=len(proofs),
                win_same_owner_later_true_cover_ack_copy=0,linux_ack_same_pn=0,linux_ack_same_pn_key=0,
                linux_ack_same_direct_fec=0,linux_ack_actual_inbox_owner=0,exact_both_owners_with_advances=0)
    covering={}
    for tx in a:
        mark,episode,data_pn,owner,flow,front,gen_us,enter,leave,pn,g,key=tx
        need(mark==6 and episode==data_pn==flow==front==gen_us==0 and owner>0 and 0<enter<=leave and pn>0 and g>0,
             "ORIGINAL_ACTUAL_WINDOWS_SUBMIT")
        prior=[end for o,win_advance,end in proofs if o==owner and win_advance<=enter and at_least(ack(key),end)]
        if not prior:continue
        counts["win_same_owner_later_true_cover_ack_copy"]+=1
        counts["linux_ack_same_pn"]+=int(any(pn==p for p,_ in linux_fields))
        match=[l for z,l in zip(linux_fields,b) if z==(pn,key)]
        if len(match)!=1:continue
        counts["linux_ack_same_pn_key"]+=1
        l=match[0]
        counts["linux_ack_same_direct_fec"]+=int(bool(l[0]&DIRECT))
        counts["linux_ack_actual_inbox_owner"]+=int(l[0]&(INBOX|OWNER)==INBOX|OWNER)
        if disposition(l,2)=="EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA" and any(at_least(l[10],end) for end in prior):
            counts["exact_both_owners_with_advances"]+=1
            if rolling:
                for ordinal,head,data_pn,start,end,data_gen,advanced in rolling_proofs:
                    old_una=l[9]>>32
                    if (owner==head[0] and advanced<=enter and l[1]==data_gen and
                        0<((end-old_una)&MASK)<H and at_least(l[10],end) and at_least(ack(key),end)):
                        covering.setdefault((ordinal,data_pn),[]).append((pn,l[8]))
    counts.update(linux_original_rows=all_src,linux_original_selected_span_rows=len(src),windows_head_scopes=len(windows),forward_partition=dict(forward_bins))
    print("WBD_M0_ORIGINAL_CAL_STAGE_COUNTS "+json.dumps(counts),flush=True)
    need(counts["exact_both_owners_with_advances"]>0,"ORIGINAL_LINUX_ACK_DIRECT_AND_ADVANCED")
    if rolling:
        valid=False
        for first in rolling_proofs:
            for second in rolling_proofs:
                i,h1,p1,s1,e1,g1,_=first
                j,h2,p2,s2,e2,g2,_=second
                if (j==i+1 and h1[:2]==h2[:2] and h1[5]<h2[3] and h1[-1]=="owner_advanced" and
                    h2[-1]=="owner_advanced" and p1!=p2 and g1==g2 and
                    (s2-e1)&MASK<H and 0<((e2-e1)&MASK)<H and
                    any(a!=b and o1==o2 for a,o1 in covering.get((i,p1),[]) for b,o2 in covering.get((j,p2),[]))):
                    valid=True
        print("WBD_M0_ROLLING_CAL_STAGE_COUNTS "+json.dumps({
            "qualified_forward":len(rolling_proofs),"qualified_reverse_episodes":len(covering),"slot_reused":int(valid)}),flush=True)
        need(valid,"ORIGINAL_TWO_DISTINCT_REARMED_DATA_ACK_CHAINS")
        counts.update(verified_distinct_originals=2,verified_distinct_covering_ack_advances=2,slot_reused=1)
    return dict(status="DIAGNOSTIC_ONLY",classification="EXACT_CAL_ORIGINAL_DATA_ACK_OWNER_ADVANCED",
        linux_actual_fixed6_original_copies=len(src),linux_unretained=ev,**counts,
        windows_ack_link="SAME_OWNER_COVER_AFTER_REAL_FRONTIER_ADVANCE_NOT_SAME_CALL_CAUSAL",cross_endpoint_clock="NOT_USED")
