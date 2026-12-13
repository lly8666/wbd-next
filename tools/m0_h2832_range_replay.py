"""Replay observed ingress optimistically as verified, not actual auth or batch state."""
import bisect,collections,json,pathlib,sys
from m0_h2830_outer_arrival import read_pcap
def replay(ev,cap):
    ref=ev[0][1]
    def rel(s):return ((s-ref+(1<<31))&0xffffffff)-(1<<31)
    nxt=min(rel(s) for _,s,_ in ev);future=[];stalled=None;omitted=peak=abandoned=0
    for t,s,n in ev:
        lo=rel(s);hi=lo+n
        if hi>nxt:
            if lo<=nxt:nxt=max(nxt,hi)
            else:
                a=bisect.bisect_left(future,(lo,))
                if a and future[a-1][1]>=lo:a-=1
                z=a
                while z<len(future) and future[z][0]<=hi:
                    lo=min(lo,future[z][0]);hi=max(hi,future[z][1]);z+=1
                if z==a and len(future)>=cap:omitted+=1
                else:future[a:z]=[(lo,hi)]
            while future and future[0][0]<=nxt:nxt=max(nxt,future.pop(0)[1])
        peak=max(peak,len(future))
        if not future:stalled=None
        elif stalled is None or stalled[0]!=nxt:stalled=(nxt,t)
        elif t-stalled[1]>=250_000_000:
            nxt=max(nxt,future[-1][1]);future.clear();stalled=None;abandoned+=1
    return dict(cap=cap,peak_disjoint=peak,omitted_insertions=omitted,abandon_events=abandoned)
for path in pathlib.Path(sys.argv[1]).rglob("h2830-rx.pcap"):
    flows=collections.defaultdict(list)
    for t,k in read_pcap(path):flows[k[:3]].append((t,k[3],k[4]))
    rows=[]
    for ev in flows.values():
        if len(ev)<100:continue
        ev.sort()
        rows.append(dict(packets=len(ev),caps=[replay(ev,c) for c in (256,512,1024,2048,8192)]))
    print("WBD_H2832_REPLAY",json.dumps(dict(case=str(path.parent),rows=rows,scope="optimistic ingress, unknown initial state, per-packet abandon approximation")),flush=True)
