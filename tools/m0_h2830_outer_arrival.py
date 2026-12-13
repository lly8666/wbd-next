"""H2830 external short-window outer sequence arrival ledger, no product change.
Classic Ethernet pcap, same-host timestamps; only observed first arrival before
repeated TX is conclusive. Late/missing capture is not proof of loss.
"""
import pathlib,struct,re,collections
def read_pcap(path):
    with path.open("rb") as f:
        head=f.read(24)
        magic=head[:4]
        endian,scale={b"\xd4\xc3\xb2\xa1":("<",1000),b"\xa1\xb2\xc3\xd4":(">",1000),b"\x4d\x3c\xb2\xa1":("<",1),b"\xa1\xb2\x3c\x4d":(">",1)}[magic]
        assert struct.unpack_from(endian+"I",head,20)[0]==1
        while header:=f.read(16):
            sec,frac,n,wire=struct.unpack(endian+"IIII",header)
            b=f.read(n)
            assert len(b)==n
            if len(b)<54 or b[12:14]!=b"\x08\x00":continue
            ip=14; ihl=(b[ip]&15)*4; tcp=ip+ihl
            if b[ip+9]!=6 or len(b)<tcp+20:continue
            total=struct.unpack_from("!H",b,ip+2)[0]
            th=(b[tcp+12]>>4)*4
            payload=total-ihl-th
            if payload<=0:continue
            sp,dp,seq=struct.unpack_from("!HHI",b,tcp)
            yield sec*10**9+frac*scale,(b[ip+12:ip+20],sp,dp,seq,payload)
def ledger(d):
    stats={}
    for side in ("tx","rx"):
        log=(d/("h2830-"+side+".log")).read_text()
        m=re.search(r"(\d+) packets dropped by kernel",log)
        stats[side]={"kernel_drop":int(m[1]) if m else None,"log":log[-500:]}
    first={}; repeats=[]
    for t,k in read_pcap(d/"h2830-tx.pcap"):
        if k in first:repeats.append((t,k))
        else:first[k]=t
    rx={}
    for t,k in read_pcap(d/"h2830-rx.pcap"):
        rx.setdefault(k,t)
    lo=min(first.values());hi=max(first.values())
    counts=collections.Counter(); ages=[]
    for t,k in repeats:
        if first[k]<lo+1_000_000_000 or t>hi-500_000_000:continue
        counts["eligible_repeat"]+=1
        arrival=rx.get(k)
        if arrival is not None and first[k]<=arrival<t:
            counts["first_observed_rx_before_repeat_tx"]+=1
            ages.append((t-arrival)/1e6)
        elif arrival is not None:counts["first_observed_rx_at_or_after_repeat_tx"]+=1
        else:counts["no_observed_rx"]+=1
    ages.sort()
    return {"status":"CAPTURE_NO_REPORTED_KERNEL_DROP" if all(x["kernel_drop"]==0 for x in stats.values()) else "CAPTURE_INCOMPLETE",
        "capture":stats,"tx_unique":len(first),"rx_unique":len(rx),"all_repeat":len(repeats),"classification":dict(counts),
        "pre_repeat_arrival_lead_ms_p50":ages[len(ages)//2] if ages else None,
        "scope":"packet tuple/seq/length; not authenticated application delivery; window bounded; not performance qualification"}
