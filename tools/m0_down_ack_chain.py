"""Runner-private ACK-chain readback; output only safe counts and classifications."""
import re,struct
ROW=struct.Struct("<11Q72s")
MASK=(1<<32)-1
H=1<<31
COPY=7
AUTH,DIRECT,INBOX,FULL,CLOSED,OWNER,OK,SNAP,COVER,ADV=(1,2,4,8,16,32,64,128,256,512)
WIN_CAP=1
WIN_SUBMIT_CAL_CAP=4
LINUX_BUSINESS_CAP=6
LINUX_CAL_CAP=16

def need(ok,reason):
    if not ok: raise ValueError(reason)

def key_valid(h):
    n=h[8]
    return (h[:8]==bytes.fromhex("0a420002c0000202") and 20<=n<=60 and n%4==0 and
            h[9:13]==struct.pack("!HH",54393,5402) and h[21]>>4==n//4 and h[22]&0x3f==0x10 and
            h[25:27]==b"\0\0" and not any(h[9+n:]))
def ack(key):return struct.unpack("!I",key[17:21])[0]
def delta(a,b):return (a-b)&MASK
def at_least(a,b):return delta(a,b)<H

def decode(blob,role,mode,cap):
    need(len(blob)>=12 and blob[:8]==b"R4K1"+bytes((role,mode,0,0)),"ACK_LEDGER_HEADER")
    n=struct.unpack("<I",blob[8:12])[0]
    need(n<=cap and len(blob)==12+n*ROW.size,"ACK_LEDGER_WIDTH")
    values=list(ROW.iter_unpack(blob[12:]))
    need(all(key_valid(x[-1]) for x in values),"ACK_LEDGER_KEY")
    return values

def read_bounds(path,role,mode,cap):
    with path.open("rb") as f:blob=f.read(12+cap*ROW.size+1)
    return decode(blob,role,mode,cap)

def validate_windows(w,mode):
    bits,scope,trigger,owner,flow,packed,g,enter,leave,pn,gen,key=w
    need(bits in (1,3,7,11,19) and owner and g,"ACK_WIN_OWNER_OR_MARK")
    before,after=packed>>32,packed&MASK
    need((mode==2 and scope==trigger==flow==0 and 0<delta(after,before)<H) or
         (mode==1 and scope==1 and trigger>0 and flow>0 and before==after),"ACK_WIN_SCOPE_FRONTIER")
    need(at_least(ack(key),after),"ACK_WIN_CUMULATIVE_FRONTIER")
    if bits&2:need(0<g<=enter<=leave and pn>0 and gen>0,"ACK_WIN_NATIVE_ATTEMPT")
    else:need(enter==leave==pn==gen==0,"ACK_WIN_NO_ATTEMPT")
    return trigger,pn,key
def validate_linux(l,mode):
    bits,gen,pn,block,index,rid,rpn,span,owner,front,af,key=l
    need(bits&1 and not bits&~1023 and gen>0 and pn>0 and index<256,"ACK_LINUX_AUTH")
    staged=bool(bits&DIRECT)
    statuses=sum(bool(bits&b) for b in (INBOX,FULL,CLOSED))
    need(statuses<=1 and (staged or not statuses),"ACK_LINUX_INBOX")
    need(not bits&(OWNER|OK|SNAP|COVER|ADV) or bool(bits&INBOX),"ACK_LINUX_OWNER_ORDER")
    need(bool(bits&OWNER)==bool(owner) and (not bits&(OK|SNAP) or owner),"ACK_LINUX_OWNER")
    need(not bits&(COVER|ADV) or bits&(OK|SNAP)==OK|SNAP,"ACK_LINUX_DISPOSITION")
    if mode==2:need(rid==rpn==span==0 and not bits&COVER,"ACK_LINUX_CAL_SCOPE")
    else:need(rid>0 and rpn>0 and 0<delta(span&MASK,span>>32)<H,"ACK_LINUX_RTO_SCOPE")
    need(not bits&SNAP or af<=MASK,"ACK_LINUX_FRONTIER")
    return pn,key

def disposition(l,mode):
    bits,_,_,_,_,_,_,span,_,front,after,key=l
    if not bits&DIRECT:return "EXACT_AUTH_ONLY_NO_PROVED_DIRECT_ORIGINAL"
    if bits&FULL:return "EXACT_AUTH_DIRECT_INBOX_FULL"
    if bits&CLOSED:return "EXACT_AUTH_DIRECT_INBOX_CLOSED"
    if not bits&INBOX:return "EXACT_AUTH_DIRECT_INBOX_UNRESOLVED"
    if not bits&OWNER:return "EXACT_INBOX_ACCEPTED_OWNER_NOT_OBSERVED"
    if not bits&OK:return "EXACT_LINUX_OWNER_ERROR"
    if not bits&SNAP:return "EXACT_LINUX_OWNER_STATE_NOT_OBSERVED"
    before,nxt=front>>32,front&MASK
    target=ack(key)
    a,n,d=(delta(t,before) for t in (target,nxt,after))
    if n>=H:return "EXACT_LINUX_OWNER_SERIAL_RANGE_UNRESOLVED"
    if a==H:return "EXACT_LINUX_OWNER_SERIAL_RANGE_UNRESOLVED"
    if a<H and a>n:
        return "EXACT_ACK_ABOVE_SND_NXT_NO_ADVANCE" if d==0 else "EXACT_LINUX_OWNER_STATE_UNRESOLVED"
    if mode==2:
        need(bool(bits&ADV)==(0<d<H and d==a),"ACK_LINUX_CAL_ADVANCE_BITS")
        return "EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA" if bits&ADV and a<=n else "EXACT_CAL_OWNER_NO_ADVANCE"
    end=span&MASK
    old=delta(end,before)
    cover=(old<H and a<=n and a>=old)
    advance=(cover and 0<d<=a and 0<old<=d)
    need(bool(bits&COVER)==cover and bool(bits&ADV)==advance,"ACK_LINUX_BOUNDARY_BITS")
    if advance:return "EXACT_OWNER_ADVANCED_UNA_OVER_RTO"
    if d==0 and at_least(before,end):
        return "EXACT_ALREADY_COVERED_DUP_OR_OLD_ACK" if a==0 or a>H else "EXACT_ALREADY_COVERED_NO_NEW_ADVANCE"
    if d==0:return "EXACT_OWNER_NO_UNA_ADVANCE"
    return "EXACT_OWNER_OTHER_UNA_ADVANCE"

def classify(win,linux,mode,forward=()):
    need(len(win)<=WIN_CAP and len(linux)<=(LINUX_CAL_CAP if mode==2 else LINUX_BUSINESS_CAP),"ACK_BOUNDED_ROWS")
    widx=[validate_windows(w,mode) for w in win]
    lidx=[validate_linux(l,mode) for l in linux]
    safe={"status":"DIAGNOSTIC_ONLY","mode":"GE0_ORDINARY_POSITIVE_GATE" if mode==2 else "GE20_BELOW_FRONTIER_ACK_DIAGNOSTIC",
          "windows_rows":len(win),"linux_rows":len(linux),"unique_reverse_ack_match":0,
          "first_original":"NOT_ATTRIBUTED","absence":"NOT_EVIDENCE_OF_LOSS","cross_endpoint_clock":"NOT_USED"}
    if mode==2:
        safe["ordinary_calibration_counts"]={
            "linux_candidate_cap":LINUX_CAL_CAP,"linux_candidates_recorded":len(linux),
            "linux_candidates_auth_direct":sum(row[0]&DIRECT!=0 for row in linux),
            "linux_candidates_inbox_accepted":sum(row[0]&INBOX!=0 for row in linux),
            "linux_candidates_owner_advanced":sum(disposition(row,2)=="EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA" for row in linux),
            "same_ack_pn":0,"same_pn_and_header":0,"same_pn_header_and_owner_advance":0}
    if not win:return dict(safe,classification="INCONCLUSIVE_NO_WIN_ACK_ROW")
    w=win[0];trigger,pn,key=widx[0]
    safe["actual_win_ack_copy"]=w[0]==COPY
    if w[0]!=COPY:return dict(safe,classification={1:"WIN_ACK_GENERATED_ATTEMPT_NOT_OBSERVED",3:"WIN_ACK_ATTEMPT_DISPOSITION_UNKNOWN",11:"WIN_ACK_ACTUAL_SUBMIT_UNCERTAIN",19:"WIN_ACK_DEFINITELY_NOT_COPIED"}[w[0]])
    if mode==1 and trigger not in forward:return dict(safe,classification="INCONCLUSIVE_NO_EXACT_FORWARD_RTO_OWNER_LINK")
    same=[l for l,k in zip(linux,lidx) if k[0]==pn]
    if mode==2:
        counts=safe["ordinary_calibration_counts"]
        exact=[l for l in same if l[-1]==key]
        counts.update(same_ack_pn=len(same),same_pn_and_header=len(exact),
                      same_pn_header_and_owner_advance=sum(disposition(l,2)=="EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA" for l in exact))
    if len(same)!=1:return dict(safe,classification="INCONCLUSIVE_NO_UNIQUE_REVERSE_ACK_PN")
    other=same[0]
    if other[-1]!=key:return dict(safe,classification="INCONCLUSIVE_SAME_PN_KEY_MISMATCH")
    if mode==1 and other[6]!=trigger:return dict(safe,classification="INCONCLUSIVE_REVERSE_ACK_SCOPED_TO_OTHER_RTO")
    label=disposition(other,mode)
    return dict(safe,classification=label,unique_reverse_ack_match=1)

def classify_ordinary_submit(win,linux):
    """Healthy-only: Win owned object at native submit; no generation-call claim."""
    need(len(win)<=WIN_SUBMIT_CAL_CAP and len(linux)<=LINUX_CAL_CAP,"ACK_SUBMIT_CAL_BOUNDS")
    lidx=[validate_linux(l,2) for l in linux]
    win_pn=set()
    for w in win:
        bits,scope,trigger,owner,flow,front,gen,enter,leave,pn,entry,key=w
        need(bits==(COPY&~1) and scope==trigger==flow==front==gen==0,"ACK_SUBMIT_CAL_MODE_OR_STAGE")
        need(owner>0 and pn>0 and entry>0 and 0<enter<=leave and pn not in win_pn,"ACK_SUBMIT_CAL_NATIVE_ID")
        win_pn.add(pn)
    pairs=[(w,l) for w in win for l,k in zip(linux,lidx) if k[0]==w[9]]
    counts={pn:sum(w[9]==pn for w,_ in pairs) for pn in win_pn}
    same=[(w,l) for w,l in pairs if counts[w[9]]==1 and w[-1]==l[-1]]
    stages=[disposition(l,2) for _,l in same]
    advanced=sum(label=="EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA" for label in stages)
    if advanced:label="EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA"
    elif same:
        label="EXACT_CAL_NO_OWNER_ADVANCE_IN_MATCHED_ACKS"
    elif pairs:label="INCONCLUSIVE_ACK_HEADER_OR_MULTIPLICITY"
    elif win:label="INCONCLUSIVE_NO_UNIQUE_REVERSE_ACK_PN"
    else:label="INCONCLUSIVE_NO_WIN_ACK_ROW"
    tally={k:stages.count(k) for k in sorted(set(stages))}
    return {"status":"DIAGNOSTIC_ONLY","mode":"GE0_ORDINARY_OWNED_SUBMIT_POSITIVE_GATE",
        "classification":label,"ordinary_witness_scope":"WINDOWS_OWNED_TX_AT_NATIVE_SUBMIT_ONLY",
        "win_specific_rx_generation_relation":"NOT_MEASURED","windows_rows":len(win),"linux_rows":len(linux),
        "actual_win_ack_copy":bool(win),"unique_reverse_ack_match":len(same),
        "ordinary_calibration_counts":{"windows_candidate_cap":WIN_SUBMIT_CAL_CAP,
            "linux_candidate_cap":LINUX_CAL_CAP,"linux_candidates_recorded":len(linux),
            "linux_candidates_auth_direct":sum(row[0]&DIRECT!=0 for row in linux),
            "linux_candidates_inbox_accepted":sum(row[0]&INBOX!=0 for row in linux),
            "linux_candidates_owner_advanced":sum(disposition(row,2)=="EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA" for row in linux),
            "same_ack_pn":sum(n==1 for n in counts.values()),"same_pn_and_header":len(same),
            "same_pn_header_and_owner_advance":advanced,"exact_match_stage_counts":tally},
         "first_original":"NOT_ATTRIBUTED","absence":"NOT_EVIDENCE_OF_LOSS","cross_endpoint_clock":"NOT_USED"}

def forward_rto_pns(private):
    from m0_route4_postauth_fixture import HELD_MULTI_WIN,HELD_LINUX,_bounded_rows
    wins=_bounded_rows(private/"win.bin",b"R4A2",HELD_MULTI_WIN,8)
    if not wins:return ()
    linux=_bounded_rows(private/"linux.retry.bin",b"R4S1",HELD_LINUX,512)
    below=[r[:5]+r[7:] for r in wins if r[5]==1]
    if [r[0] for r in below]!=[1,2,3,4] or below[0][1]!=1 or below[2][1]!=1:return ()
    f=below[0]
    key=(f[10],f[5],f[4],f[6],f[7])
    ok=[r for r in linux if r[9] and (r[1],r[5],r[8],r[6],r[7])==key]
    return (f[10],) if len(ok)==1 else ()

def report(private,mode,wlog,llog,ordinary_submit=False):
    n=2 if mode=="calibration" else 1
    need(not ordinary_submit or n==2,"ACK_SUBMIT_CAL_SCOPE_ONLY")
    wm=3 if ordinary_submit else n
    wp=private/"win.acktx.bin";lp=private/"linux.ackrx.bin"
    wi,li=wp.is_file(),lp.is_file()
    if not wi or not li:
        # No path, PN, packet, or owner/header fields go into Actions logs.
        raise ValueError("ACK_PRIVATE_LEDGER_MISSING_AFTER_STOP "+
            f"win_file={int(wi)} linux_file={int(li)} "+
            f"win_stop={int('WBD_ROUTE4_WIN_ACK_STOP ' in wlog)} linux_stop={int('WBD_ROUTE4_ACK_RX_STOP ' in llog)}")
    win=read_bounds(wp,1,wm,WIN_SUBMIT_CAL_CAP if ordinary_submit else WIN_CAP)
    linux=read_bounds(lp,2,n,LINUX_CAL_CAP if n==2 else LINUX_BUSINESS_CAP)
    wr=re.findall(r"^WBD_ROUTE4_WIN_ACK_STOP mode=(\d+) generated=(\d+) submitted=(\d+) copied=(\d+) uncertain=(\d+) not_sent=(\d+) written=1 row_width=160\r?$",wlog,re.M)
    lr=re.findall(r"^WBD_ROUTE4_ACK_RX_STOP mode=(\d+) scopes=(\d+) auth=(\d+) output_ok=1\r?$",llog,re.M)
    need(len(wr)==len(lr)==1,"ACK_MISSING_OR_UNWRITTEN_STOP")
    need(tuple(map(int,wr[0]))==(wm,0 if ordinary_submit else len(win),*(sum(bool(x[0]&bit) for x in win) for bit in (2,4,8,16))),
         "ACK_WINDOWS_RUNTIME_COUNTS")
    m,scopes,count=map(int,lr[0])
    need(m==n and count==len(linux) and scopes<=(0 if n==2 else 3),"ACK_LINUX_RUNTIME_COUNTS")
    result=(classify_ordinary_submit(win,linux) if ordinary_submit else
            classify(win,linux,n,forward_rto_pns(private) if n==1 else ()))
    result.update(windows_stop_written=True,linux_stop_written=True,linux_rto_windows_armed=scopes)
    return result

def selftest():
    def k(a):
        return bytes.fromhex("0a420002c0000202")+bytes((20,))+struct.pack("!HHIIBBHHH",54393,5402,123,a,0x50,0x10,1024,0,0)+bytes(43)
    def w(a=120,pn=700,bits=7,cal=False):
        return (bits,0 if cal else 1,0 if cal else 901,5,0 if cal else 6,((a-10 if cal else a)<<32)|a,10,20,30,pn,9,k(a))
    def l(a=120,pn=700,stage=AUTH|DIRECT|INBOX|OWNER|OK|SNAP|COVER|ADV,cal=False,b=100,n=150,after=120,retry=901):
        return (stage,1,pn,2,1,0 if cal else 3,0 if cal else retry,0 if cal else (100<<32)|120,4 if stage&OWNER else 0,(b<<32)|n if stage&SNAP else 0,after if stage&SNAP else 0,k(a))
    def c(ws,ls,mode=1,f=(901,)):return classify(ws,ls,mode,f)["classification"]
    assert c([w()],[l()])=="EXACT_OWNER_ADVANCED_UNA_OVER_RTO"
    cal=l(cal=True,stage=AUTH|DIRECT|INBOX|OWNER|OK|SNAP|ADV)
    cals=[l(cal=True,pn=n,stage=AUTH|DIRECT|INBOX|OWNER|OK|SNAP|ADV) for n in range(101,116)]+[cal]
    tested=classify([w(cal=True)],cals,2)
    assert tested["classification"]=="EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA" and tested["ordinary_calibration_counts"]=={
        "linux_candidate_cap":16,"linux_candidates_recorded":16,"linux_candidates_auth_direct":16,
        "linux_candidates_inbox_accepted":16,"linux_candidates_owner_advanced":16,
        "same_ack_pn":1,"same_pn_and_header":1,"same_pn_header_and_owner_advance":1}
    assert c([w(cal=True)],cals[:2],2,())=="INCONCLUSIVE_NO_UNIQUE_REVERSE_ACK_PN"
    assert LINUX_BUSINESS_CAP==6 and WIN_CAP==1
    submit=lambda pn:(COPY&~1,0,0,5,0,0,0,20,30,pn,9,k(120))
    mixed=classify_ordinary_submit([submit(101),submit(700)],[l(pn=101,cal=True,stage=AUTH),cal])
    assert mixed["classification"]=="EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA"
    assert mixed["ordinary_calibration_counts"]["same_pn_header_and_owner_advance"]==1
    assert mixed["ordinary_calibration_counts"]["exact_match_stage_counts"]=={
         "EXACT_AUTH_ONLY_NO_PROVED_DIRECT_ORIGINAL":1,"EXACT_CAL_ORDINARY_ACK_ADVANCED_UNA":1}
    assert classify_ordinary_submit([submit(101)],[l(pn=101,cal=True,stage=AUTH)])["classification"]=="EXACT_CAL_NO_OWNER_ADVANCE_IN_MATCHED_ACKS"
    assert classify_ordinary_submit([submit(700)],[cal,cal])["classification"]=="INCONCLUSIVE_ACK_HEADER_OR_MULTIPLICITY"
    assert c([w()],[l(pn=701)])=="INCONCLUSIVE_NO_UNIQUE_REVERSE_ACK_PN"
    assert c([w()],[l(a=121)])=="INCONCLUSIVE_SAME_PN_KEY_MISMATCH"
    assert c([w()],[l(retry=902)])=="INCONCLUSIVE_REVERSE_ACK_SCOPED_TO_OTHER_RTO"
    assert c([w(bits=11)],[l()])=="WIN_ACK_ACTUAL_SUBMIT_UNCERTAIN"
    assert c([w()],[l(stage=AUTH|DIRECT|FULL)])=="EXACT_AUTH_DIRECT_INBOX_FULL"
    assert c([w()],[l(stage=AUTH|DIRECT|INBOX|OWNER|OK|SNAP|COVER,b=120,after=120)])=="EXACT_ALREADY_COVERED_DUP_OR_OLD_ACK"
    assert c([w()],[l(stage=AUTH|DIRECT|INBOX|OWNER|OK|SNAP,n=115,after=100)])=="EXACT_ACK_ABOVE_SND_NXT_NO_ADVANCE"
    assert c([w()],[l(),l()])=="INCONCLUSIVE_NO_UNIQUE_REVERSE_ACK_PN"
    assert c([w()],[l()],1,())=="INCONCLUSIVE_NO_EXACT_FORWARD_RTO_OWNER_LINK"
    need(decode(b"R4K1\1\1\0\0"+struct.pack("<I",1)+ROW.pack(*w()),1,1,1)==[w()],"ACK_BYTE_LAYOUT")
    print("WBD_DOWN_ACK_COLD_SELFTEST exact calibrated/real ADVANCE, duplicate, FULL, noncopy, same-PN-different-key, other RTO, above-SND.NXT, ambiguity")

if __name__=="__main__":selftest()
