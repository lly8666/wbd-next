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
    need(mode=="calibration" and not ordinary_submit,"ORIGINAL_POSITIVE_MODE")
    src,ev=original(private/"linux.origin.bin",1)
    windows=scope_groups(private)
    a=read_bounds(private/"win.acktx.bin",1,2,1)
    b=read_bounds(private/"linux.ackrx.bin",2,2,16)
    need(len(a)==1,"ORIGINAL_CAL_REAL_WINDOWS_ACK")
    need(bool(re.search(r"^WBD_M0_ORIGINAL_DATA_STOP mode=1 records=[1-8] unretained=\d+ written=1\r?$",llog,re.M))
         and bool(re.search(r"^WBD_ROUTE4_WIN_ACK_STOP mode=2 generated=1 submitted=1 copied=1 uncertain=0 not_sent=0 written=1 row_width=160\r?$",wlog,re.M))
         and bool(re.search(r"^WBD_ROUTE4_ACK_RX_STOP mode=2 scopes=0 auth=\d+ output_ok=1\r?$",llog,re.M))
         and bool(re.search(r"^WBD_ROUTE4_POST_STORE rows=\d+ cap=24 overflow=0 invalid=0 written=1 row_width=48\r?$",wlog,re.M)),
         "ORIGINAL_RUNTIME_STOP_RECEIPTS")
    tx=a[0];mark,episode,data_pn,owner,flow,front,gen_us,enter,leave,pn,g,key=tx
    _,p,k=validate_windows(tx[:1]+(0,0,owner,0)+tx[5:],2)
    need(mark==7 and episode>0 and data_pn>0 and flow>0 and g>0 and p==pn and k==key,"ORIGINAL_WIN_TRUE_ACK_COPY")
    need(1<=episode<=len(windows),"ORIGINAL_ACK_SCOPE_MISSING")
    head,groups=windows[episode-1]
    need((owner,flow)==head[:2],"ORIGINAL_SAME_WIN_OWNER_FLOW")
    f=[rs for rs in groups.values() if rs and rs[0][10]==data_pn]
    need(len(f)==1 and len(f[0])==4,"ORIGINAL_EXACT_DATA_STAGE_SET")
    stages=f[0]
    verdict,count=_held_join(src,stages,head)
    need(count==1 and verdict=="EXACT_OWNER_ADVANCED_ACK_TX_UNMEASURED","ORIGINAL_FORWARD_COPIED_AND_ADVANCED")
    o=stages[3]
    data_seq=stages[0][5];data_end=(data_seq+stages[0][4])&MASK
    need((front>>32,front&MASK)==(o[10]&MASK,o[10]>>32) and o[9]<=gen_us
         and at_least(ack(key),data_end),"ORIGINAL_WIN_ACK_COVERS_SAME_DATA")
    match=[l for l in b if validate_linux(l,2)==(pn,key)]
    need(len(match)==1 and disposition(match[0],2)=="EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA"
         and at_least(match[0][10],data_end),"ORIGINAL_LINUX_ACK_DIRECT_AND_ADVANCED")
    return dict(status="DIAGNOSTIC_ONLY",classification="EXACT_CAL_ORIGINAL_DATA_ACK_OWNER_ADVANCED",
        linux_actual_fixed6_original_copies=len(src),linux_unretained=ev,windows_head_scopes=len(windows),
        same_original_copy_auth_direct_inbox_and_owner=1,same_covering_ack_copy_direct_and_owner=1,cross_endpoint_clock="NOT_USED")
