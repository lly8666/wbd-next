"""Cold, fixture-only matching of actual Windows copied RTO to Linux receiver receipts."""
import collections
import ipaddress
import json
import pathlib
import re
import struct
import sys

WIN=struct.Struct("<QQQQQIIIHBBI")
MAX_WIN=512
MAX_LINUX=36
MASK=(1<<32)-1
ADDR=int.from_bytes(ipaddress.IPv4Address("10.66.0.2").packed+ipaddress.IPv4Address("192.0.2.2").packed,"big")
PORTS=(54393<<16)|5402

def limited(path,n):
    with path.open("rb") as f:
        b=f.read(n+1)
    assert len(b)<=n,"observed ledger exceeds tested byte bound"
    return b

def win_rows(raw,stop):
    generated,resolved,copied,unresolved,overflow,invalid=stop
    assert WIN.size==60 and raw[:4]==b"R4S1" and 8<=len(raw)<=8+MAX_WIN*60,"invalid Windows ledger"
    n=int.from_bytes(raw[4:8],"little")
    assert n==resolved and n<=generated and n<=MAX_WIN and unresolved==generated-n and len(raw)==8+n*60
    result={}
    ids=[]; gens=set(); copied_pn=set()
    for i,pn,emit,begin,end,seq,ts,te,span,accepted,unused,gen in WIN.iter_unpack(raw[8:]):
        assert 0<i<=min(generated,MAX_WIN) and 0<emit<=begin<=end and span>0 and accepted in (0,1)
        assert not unused and bool(pn)==bool(accepted) and gen>0
        ids.append(i); gens.add(gen)
        if accepted:
            assert pn not in copied_pn,"Windows actual copied PN is ambiguous"
            copied_pn.add(pn)
            result[(pn,seq,span,ts,te)]=True
    assert ids==sorted(set(ids)) and len(gens)<=1 and copied==len(result)
    assert overflow==max(0,generated-MAX_WIN),"Windows cap count disagreement"
    return result,{"generated":generated,"resolved":resolved,"copied":copied,"unresolved":unresolved,"overflow":overflow,"invalid":invalid}

def linux_rows(raw,generation):
    assert 0<len(raw)<=32768 and raw.endswith(b"\n"),"bad Linux ledger length or incomplete flush"
    lines=raw.decode("ascii").splitlines()
    h=re.fullmatch(r"R4L1\tgeneration\t(\d+)\tdropped\t(\d+)\tepisodes\t(\d+)",lines[0])
    assert h,"bad Linux cold ledger header"
    gen,dropped,episodes=map(int,h.groups())
    assert gen==generation and gen>0 and 0<=episodes<=3 and len(lines)-1<=MAX_LINUX
    groups={}
    for line in lines[1:]:
        p=line.split("\t")
        assert len(p)==16 and all(x.isdecimal() for x in p),"bad Linux stage row"
        stage,e,slot,at,flow,frontier,addr,ports,pn,seq,span,ts,te,block,index,b_a=map(int,p)
        assert 1<=stage<=7 and 1<=e<=episodes and 1<=slot<=2 and at>=0 and flow>0
        assert (addr,ports)==(ADDR,PORTS),"receiver sampled a different tuple"
        assert 0<pn<1<<64 and 0<=seq<=MASK and 0<span<1<<16 and ((frontier-seq)&MASK)<span
        assert 0<=frontier<=MASK and 0<=ts<=MASK and 0<=te<=MASK and 0<=index<256 and 0<=block<1<<64 and 0<=b_a<1<<64
        full=(pn,seq,span,ts,te); shape=(flow,frontier,block,index)
        g=groups.setdefault((e,slot),{"k":full,"shape":shape,"stages":{}})
        assert (g["k"],g["shape"])==(full,shape) and stage not in g["stages"],"stages are not of the same retained object"
        g["stages"][stage]=(at,b_a)
    assert len(groups)<=2*episodes
    c=collections.Counter()
    indexed={}
    for g in groups.values():
        stages=g["stages"]; assert 1 in stages,"no own source authentication receipt"
        if 2 in stages:assert stages[1][0]<=stages[2][0],"source local order"
        q={3,4,5}&stages.keys()
        assert len(q)<=1 and (not q or 2 in stages),"Linux queue states inconsistent"
        if q:assert stages[2][0]<=stages[tuple(q)[0]][0],"Linux queue receipt would precede own frame"
        owner={6,7}&stages.keys()
        assert len(owner)<=1 and (not owner or 3 in stages),"owner event without exact accepted channel item"
        label="AUTH_ONLY_NO_DIRECT_RECEIPT"
        if 2 in stages:label="EXACT_DIRECT_NO_QUEUE_RECEIPT"
        if 4 in stages:label="EXACT_LINUX_INBOX_FULL"
        if 5 in stages:label="EXACT_LINUX_INBOX_CLOSED"
        if 3 in stages:label="EXACT_LINUX_INBOX_ACCEPTED_NO_OWNER_RECEIPT"
        if owner:
            k=tuple(owner)[0]; at,ba=stages[k]
            # Owner can finish before the producer returns from a successful send;
            # do not order it after the send-result callback.
            assert at>=stages[2][0],"owner cannot predate this direct frame"
            before,after=ba>>32,ba&MASK
            assert before==g["shape"][1],"owner processed different receive head"
            label="EXACT_OWNER_ERROR" if k==7 else ("EXACT_OWNER_FRONTIER_ADVANCED" if 0<((after-before)&MASK)<1<<31 else "EXACT_OWNER_NO_PROVED_ADVANCE")
        assert g["k"] not in indexed,"Linux candidate identity ambiguous"
        indexed[g["k"]]=label
        c.update(stages.keys())
    return indexed,{"held_heads_observed":episodes,"observer_dropped_rows":dropped,
                    "owned_candidates_observed":len(indexed),"stage_counts":{str(k):c[k] for k in range(1,8)}}

def compare(win,linux,generation,stop):
    w,ws=win_rows(win,stop)
    l,ls=linux_rows(linux,generation)
    pair={i:l[i] for i in w.keys() & l.keys()}
    required_complete=not (ws["overflow"] or ws["invalid"] or ls["observer_dropped_rows"])
    if not required_complete:
        pairs=collections.Counter()
        classification="COVERAGE_INCOMPLETE"
    elif pair:
        pairs=collections.Counter(pair.values())
        classification="HAS_EXACT_POSITIVE_STAGE"
    else:
        pairs=collections.Counter()
        if ws["generated"]==0:classification="NO_RTO_GENERATED"
        elif ws["copied"]==0:classification="NO_ACTUAL_COPIED_RTO"
        elif ls["held_heads_observed"]==0:classification="NO_ELIGIBLE_HEAD"
        else:classification="NO_UNIQUE_COPY_AUTH_MATCH"
    return {"status":"DIAGNOSTIC_ONLY","classification":classification,
            "exact_positive_matches":sum(pairs.values()),"matched_stage_counts":dict(pairs),
            "windows_sender":ws,"linux_receiver":ls,
            "business_direction":"WINDOWS_W1Q_TO_WSL_LINUX",
            "linux_l4_copy_scope":"REAL_TX_ONLY_REVERSE_CONTROL",
            "whole_receiver_capture":False,"head_sampling":"FIRST_THREE_225MS_DWELL_HEADS_UP_TO_6S_TWO_ORIGINAL_CANDIDATES_EACH",
            "first_original":"NOT_ATTRIBUTED","ack_return":"NOT_MEASURED","cross_endpoint_timing":"NOT_USED_FOR_ABSENCE",
            "absence":"NOT_EVIDENCE_OF_LOSS"}

def read_stopped(private,windows_log):
    marks=re.findall(r"^WBD_ROUTE4_WIN_UP_RTO_SPARSE_STOP generated=(\d+) resolved=(\d+) copied=(\d+) unresolved=(\d+) overflow=(\d+) invalid=(\d+) row_width=60\r?$",windows_log,re.M)
    ls=sorted(private.glob("linux-up.*.tsv"))
    try:
        assert len(marks)==1 and len(ls)==1,"missing/ambiguous owned Stop ledger"
        m=re.fullmatch(r"linux-up\.(\d+)\.tsv",ls[0].name)
        assert m,"bad Linux owned ledger filename"
        return compare(limited(private/"win.retry.bin",8+MAX_WIN*60),limited(ls[0],32768),
                       int(m[1]),tuple(map(int,marks[0])))
    except (AssertionError,OSError,UnicodeError,ValueError,struct.error):
        return {"status":"DIAGNOSTIC_ONLY","classification":"COVERAGE_INCOMPLETE_STOP_LEDGER",
                "exact_positive_matches":0,"absence":"NOT_EVIDENCE_OF_LOSS"}

def selftest():
    seq=0xfffffff8; span=80; frontier=5
    end=(seq+span)&MASK
    def win(pn=231,accept=1):
        return b"R4S1\x01\x00\x00\x00"+WIN.pack(1,pn,20,21,22,seq,7,8,span,accept,0,3)
    def rx(stages, pn=231, dropped=0, episodes=1, addr=ADDR):
        h=f"R4L1\tgeneration\t41\tdropped\t{dropped}\tepisodes\t{episodes}\n"
        rows=[(st,1,1,at,100,frontier,addr,PORTS,pn,seq,span,7,8,50,2,((frontier<<32)|end) if st in (6,7) else 0) for st,at in stages]
        return (h+"".join("\t".join(map(str,x))+"\n" for x in rows)).encode()
    st=(1,1,1,0,0,0)
    owner=[(1,1),(2,2),(6,3),(3,4)]
    a=compare(win(),rx(owner),41,st)
    assert a["matched_stage_counts"]=={"EXACT_OWNER_FRONTIER_ADVANCED":1}
    for q,tag in ((4,"EXACT_LINUX_INBOX_FULL"),(5,"EXACT_LINUX_INBOX_CLOSED")):
        assert compare(win(),rx([(1,1),(2,2),(q,3)]),41,st)["matched_stage_counts"]=={tag:1}
    assert compare(win(),rx([(1,1)]),41,st)["matched_stage_counts"]=={"AUTH_ONLY_NO_DIRECT_RECEIPT":1}
    assert compare(win(232),rx(owner),41,st)["classification"]=="NO_UNIQUE_COPY_AUTH_MATCH"
    assert compare(win(),rx([],episodes=0),41,st)["classification"]=="NO_ELIGIBLE_HEAD"
    assert compare(b"R4S1\x00\x00\x00\x00",rx(owner),41,(0,0,0,0,0,0))["classification"]=="NO_RTO_GENERATED"
    assert compare(win(0,0),rx(owner),41,(1,1,0,0,0,0))["classification"]=="NO_ACTUAL_COPIED_RTO"
    assert compare(win(),rx(owner,dropped=1),41,st)["classification"]=="COVERAGE_INCOMPLETE"
    for invalid in (rx(owner,addr=ADDR+1),rx([(1,1),(2,2),(4,3),(6,4)]),rx(owner+[(6,5)])):
        try:compare(win(),invalid,41,st)
        except AssertionError:pass
        else:raise AssertionError("invalid or unrelated Linux identity accepted")
    assert not ({"PN","pn","seq","frontier","flow"} & a.keys())
    print("UP_PROBE_COLD_GATE exact wrap+owner, full, closed, auth-only, alternate PN, none, loss-accounted and three invalid identity negatives")

if __name__=="__main__":
    assert sys.argv[1:]==["selftest"]
    selftest()
