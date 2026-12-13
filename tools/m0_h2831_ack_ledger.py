"""Compare actual observed ACKs and forward first-arrival; no product changes.
Only classify packet-level feedback, not authenticated M3 acceptance.
"""
import bisect,collections,struct,re
from m0_h2830_outer_arrival import read_pcap
MASK=(1<<32)-1
def ack_packets(path):
    with path.open("rb") as f:
        h=f.read(24)
        endian,scale={b"\xd4\xc3\xb2\xa1":("<",1000),b"\xa1\xb2\xc3\xd4":(">",1000),b"\x4d\x3c\xb2\xa1":("<",1),b"\xa1\xb2\x3c\x4d":(">",1)}[h[:4]]
        assert struct.unpack_from(endian+"I",h,20)[0]==1
        while hdr:=f.read(16):
            sec,frac,n,_=struct.unpack(endian+"IIII",hdr);b=f.read(n)
            assert len(b)==n
            if len(b)<54 or b[12:14]!=b"\x08\x00":continue
            tcp=14+(b[14]&15)*4
            if b[23]!=6 or len(b)<tcp+20 or not b[tcp+13]&16:continue
            sp,dp,seq,ack=struct.unpack_from("!HHII",b,tcp)
            end=tcp+(b[tcp+12]>>4)*4
            opts=b[tcp+20:end];sacks=[];i=0
            while i<len(opts):
                kind=opts[i]
                if kind==0:break
                if kind==1:i+=1;continue
                if i+1>=len(opts):break
                ln=opts[i+1]
                if ln<2 or i+ln>len(opts):break
                if kind==5 and (ln-2)%8==0:
                    sacks.extend(struct.unpack_from("!II",opts,j) for j in range(i+2,i+ln,8))
                i+=ln
            key=(b[26:34],sp,dp,seq,ack,opts)
            yield sec*10**9+frac*scale,key,ack,sacks
def rel(a,b):
    return ((a-b+(1<<31))&MASK)-(1<<31)
def correlate(d):
    drops={}
    for side in ("tx","rx","ack-tx","ack-rx"):
        m=re.search(r"(\d+) packets dropped by kernel",(d/("h2830-"+side+".log")).read_text())
        drops[side]=int(m[1]) if m else None
    sent=collections.defaultdict(list)
    for t,k,ack,sacks in ack_packets(d/"h2830-ack-tx.pcap"):sent[k].append(t)
    feedback=[]
    for t,k,ack,sacks in ack_packets(d/"h2830-ack-rx.pcap"):
        times=sent.get(k,[])
        # Fixed reverse netem 200ms; match nearest expected TX among identical headers.
        i=bisect.bisect_left(times,t-200_000_000)
        cand=times[max(0,i-1):i+1]
        source=min(cand,key=lambda x:abs((t-x)-200_000_000)) if cand else None
        if source is not None and abs((t-source)-200_000_000)<=25_000_000:
            feedback.append((t,source,k[2],ack,sacks))
    feedback.sort(key=lambda x:x[0]);ft=[x[0] for x in feedback]
    first={};repeats=[]
    for t,k in read_pcap(d/"h2830-tx.pcap"):
        if k in first:repeats.append((t,k))
        else:first[k]=t
    rx={}
    for t,k in read_pcap(d/"h2830-rx.pcap"):rx.setdefault(k,t)
    lo=min(first.values());hi=max(first.values())
    counts=collections.Counter()
    for t,k in repeats:
        arrival=rx.get(k)
        if first[k]<lo+1_000_000_000 or t>hi-500_000_000 or arrival is None or not first[k]<=arrival<t:continue
        counts["eligible_already_arrived"]+=1
        seq,length=k[3],k[4]
        positive=False;gap_before=False;gap_after=False;old_gap=False;matched=0
        # Look at ACKs actually observed at sender, emitted since first TX.
        for at,emitted,port,ack,sacks in feedback[bisect.bisect_left(ft,max(first[k],t-1_500_000_000)):bisect.bisect_left(ft,t)]:
            if port!=k[1] or emitted<first[k]:continue
            matched+=1
            end=(seq+length)&MASK
            covered=rel(end,ack)<=0 or any(rel(seq,l)>=0 and rel(end,r)<=0 for l,r in sacks)
            gap=rel(seq,ack)>=0 and any(rel(r,end)>=0 for l,r in sacks) and not covered
            if covered:positive=True
            if gap and emitted<arrival:gap_before=True
            if gap and emitted>=arrival:gap_after=True
            if gap and emitted-arrival>=50_000_000:old_gap=True
        counts["matched_feedback"]+=bool(matched)
        counts["positive_before_repeat"]+=positive
        counts["gap_before_first_rx"]+=gap_before
        counts["gap_after_first_rx"]+=gap_after
        counts["gap_after_first_rx_50ms"]+=old_gap
        counts["gap_after_rx_without_observed_positive"]+=gap_after and not positive
    return {"capture_drops":drops,"matched_ack_events":len(feedback),"counts":dict(counts),
        "scope":"Nonexclusive per-repeat evidence, observed wire ACK only. Header match nearest fixed reverse 200ms within25ms, capture bounds; no actual owner nomination trace or M3 auth inference."}
