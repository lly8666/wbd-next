"""Header-only receipt of two local WSL stages for one authorized M0 test flow."""
import ctypes as C
import json
import select
import socket
import struct
import sys
import time

SRC = "10.248.82.2"
SPORT, PORT = 443, 41031
TAPS = ("l4router0", "eth0")
CAP = 12000
TS = getattr(socket,"SO_TIMESTAMPNS",35)

class Filter(C.Structure):
    _fields_ = [("code",C.c_ushort),("jt",C.c_ubyte),("jf",C.c_ubyte),("k",C.c_uint32)]

class Program(C.Structure):
    _fields_ = [("len",C.c_ushort),("filter",C.POINTER(Filter))]

def open_tap(dev, direction, dst):
    # ETH_P_ALL is needed for the tx-device packet socket tap. Protocol zero
    # keeps capture inactive until the filter and exact interface are bound.
    s = socket.socket(socket.AF_PACKET,socket.SOCK_RAW,0)
    p = []
    def op(code,k=0): p.append((code,0,0,k))
    def eq(k): p.append((0x15,0,-1,k))
    def check(code,off,val): op(code,off);eq(val)
    check(0x20,0xfffff004,direction)  # SKF_AD_PKTTYPE: HOST=0, OUTGOING=4
    check(0x28,12,0x0800)
    check(0x30,14,0x45)
    check(0x30,23,6)
    op(0x28,20);op(0x54,0x3fff);eq(0)
    check(0x20,26,int.from_bytes(socket.inet_aton(SRC),"big"))
    check(0x20,30,int.from_bytes(socket.inet_aton(dst),"big"))
    check(0x28,34,SPORT);check(0x28,36,PORT)
    op(0x30,46);op(0x54,0xf0);op(0x74,2);op(0x04,34)
    op(0x16)  # return L2+IPv4+TCP headers only, including options
    op(0x06,0)
    filters = (Filter * len(p))(*[Filter(c,j,len(p)-i-2 if f==-1 else f,k)
                                  for i,(c,j,f,k) in enumerate(p)])
    prog = Program(len(filters),filters)
    lib = C.CDLL(None,use_errno=True)
    if lib.setsockopt(s.fileno(),socket.SOL_SOCKET,26,C.byref(prog),C.sizeof(prog)):
        raise OSError(C.get_errno(),"SO_ATTACH_FILTER on owned tap")
    s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,1<<20)
    s.setsockopt(socket.SOL_SOCKET,TS,1)
    s.bind((dev,3))
    return s

def row(h,anc,flags,addr,direction):
    if flags&(socket.MSG_TRUNC|socket.MSG_CTRUNC) or len(h)<54 or addr[2]!=direction:
        raise ValueError("truncated/incorrect direction")
    doff=(h[46]>>4)*4
    total=int.from_bytes(h[16:18],"big")
    if h[14]!=0x45 or not 20<=doff<=60 or len(h)!=34+doff or total<20+doff:
        raise ValueError("malformed/truncated exact header")
    [(sec,ns)]=[struct.unpack("=qq",v) for level,kind,v in anc if (level,kind)==(socket.SOL_SOCKET,TS)]
    assert 0<=ns<1_000_000_000
    payload=total-20-doff
    return (int.from_bytes(h[38:42],"big"),payload), (sec*1_000_000_000+ns,h[22])

def certify(a,b,lo,hi,include_keys=False,fixed=False):
    # IP endpoints and ports are already exact in the kernel filter.
    # Any duplicate is ambiguous, never paired by time; timings here only bound capture.
    selected={k for d in (a,b) for k,items in d.items() if any(lo<=t<=hi for t,_ in items)}
    bad={"unmatched":0,"ambiguous":0,"order_or_ttl":0}
    matches=0;keys=[];ambiguity=[]
    for k in selected:
        aa,bb=a.get(k,[]),b.get(k,[])
        if not aa or not bb:bad["unmatched"]+=1
        elif len(aa)!=1 or len(bb)!=1:
            bad["ambiguous"]+=1
            if fixed:ambiguity.append((k,(len(aa),len(bb))))
        elif aa[0][0]>bb[0][0] or aa[0][1]!=bb[0][1]+1:bad["order_or_ttl"]+=1
        else:
            matches+=1
            if include_keys:keys.append(k)
    return {"eligible":len(selected),"matched":matches,**bad,**({"keys":sorted(keys)} if include_keys else {}),**({"ambiguous_keys":sorted(ambiguity)} if fixed else {})}

def main(dst,include_keys=False,fixed=False):
    # Exactly the private runner's owned source/destination tuple. Never bind delivery capture outside these interfaces.
    packed=socket.inet_aton(dst)
    assert packed[0]==10 or packed[0]==172 and 16<=packed[1]<=31 or packed[:2]==b"\xc0\xa8","not a private runner destination"
    counts=[0,0];acks=[0,0];trunc=[0,0];overflow=[0,0];data=[{},{}]
    with open_tap(TAPS[0],0,dst) as a, open_tap(TAPS[1],4,dst) as b:
        taps=[a,b]
        start=time.time_ns();mono=time.monotonic_ns();hard=time.monotonic()+72
        stop=None
        print(json.dumps({"status":"READY","ifindex":[socket.if_nametoindex(n) for n in TAPS],
                          "kernel":__import__("platform").release(),"sock_rcvbuf":[s.getsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF) for s in taps]}),flush=True)
        while time.monotonic()<hard:
            r,_,_=select.select(taps+([0] if stop is None else []),[],[],max(0,hard-time.monotonic()))
            for s in r:
                if s==0:
                    if sys.stdin.buffer.readline().strip()!=b"stop":return 2
                    stop=time.time_ns();hard=min(hard,time.monotonic()+.6);continue
                i=taps.index(s)
                h,anc,flags,addr=s.recvmsg(128,socket.CMSG_SPACE(16))
                counts[i]+=1
                if counts[i]>CAP:overflow[i]+=1;continue
                try:k,v=row(h,anc,flags,addr,(0,4)[i])
                except (ValueError,struct.error,AssertionError):trunc[i]+=1;continue
                if k[1]==0:acks[i]+=1;continue
                data[i].setdefault(k,[]).append(v)
        stats=[struct.unpack("=II",s.getsockopt(263,6,8)) for s in taps]
        consistent=abs((time.time_ns()-start)-(time.monotonic_ns()-mono))<50_000_000
        lo,hi=start+500_000_000,(stop or start)-500_000_000
        join=certify(*data,lo,hi,include_keys,fixed)
        passed=(stop is not None and hi-lo>=8_000_000_000 and consistent and not any(trunc+overflow)
            and stats==[(n,0) for n in counts] and join["matched"]>=64
            and join["matched"]+(join["ambiguous"] if fixed else 0)==join["eligible"]
            and join["unmatched"]==join["order_or_ttl"]==0)
        report={"status":("ROUTE_TWO_TAP_POSITIVE" if fixed else "ROUTE_TWO_TAP_EXACT") if passed else "ROUTE_TWO_TAP_INCOMPLETE",
                "scope":"routed-product-Windows-downlink: l4router0-in and eth0-out only",
                "tuple":[SRC,SPORT,dst,PORT],"pkttypes":[0,4],"kernel":__import__("platform").release(),
                "devices":TAPS,"packets_and_drops":stats,"read":[*counts],"ack_only":acks,"truncated":trunc,
                "overflow":overflow,"clock_consistent":consistent,"positive_common_s":max(0,(hi-lo)/1e9),**join}
    print(json.dumps({**report,"sockets_closed":True}),flush=True)
    return 0 if passed else 2

if __name__=="__main__":
    assert len(sys.argv)==2 or sys.argv[2:] in (["route4"],["route4-fixed"])
    sys.exit(main(sys.argv[1],len(sys.argv)==3,sys.argv[2:]==["route4-fixed"]))
