"""Test-only native worker affinity; use reported separate core masks, not adjacent CPU numbers."""
import ctypes as c
from ctypes import wintypes as w
import re,time
k=c.WinDLL("kernel32",use_last_error=True)
class GA(c.Structure):
    _fields_=[("Mask",c.c_size_t),("Group",w.WORD),("Reserved",w.WORD*3)]
def bind(name,args,ret):
    f=getattr(k,name);f.argtypes=args;f.restype=ret;return f
open_thread=bind("OpenThread",[w.DWORD,w.BOOL,w.DWORD],w.HANDLE)
open_process=bind("OpenProcess",[w.DWORD,w.BOOL,w.DWORD],w.HANDLE)
close=bind("CloseHandle",[w.HANDLE],w.BOOL)
thread_pid=bind("GetProcessIdOfThread",[w.HANDLE],w.DWORD)
get_group=bind("GetThreadGroupAffinity",[w.HANDLE,c.POINTER(GA)],w.BOOL)
set_group=bind("SetThreadGroupAffinity",[w.HANDLE,c.POINTER(GA),c.POINTER(GA)],w.BOOL)
get_mask=bind("GetProcessAffinityMask",[w.HANDLE,c.POINTER(c.c_size_t),c.POINTER(c.c_size_t)],w.BOOL)
topology=bind("GetLogicalProcessorInformationEx",[c.c_int,c.c_void_p,c.POINTER(w.DWORD)],w.BOOL)
def require(ok):
    if not ok:raise c.WinError(c.get_last_error())
def affinity(h):
    g=GA();require(get_group(h,c.byref(g)));return {"group":int(g.Group),"mask":int(g.Mask)}
def physical_masks(pid):
    p=open_process(0x0400,False,pid);require(p)
    try:
        pm=c.c_size_t();sm=c.c_size_t();require(get_mask(p,c.byref(pm),c.byref(sm)))
    finally:close(p)
    n=w.DWORD();topology(0,None,c.byref(n));assert n.value
    data=c.create_string_buffer(n.value);require(topology(0,data,c.byref(n)))
    raw=data.raw[:n.value];off=0;cores=[]
    while off<len(raw):
        relation=int.from_bytes(raw[off:off+4],"little");size=int.from_bytes(raw[off+4:off+8],"little")
        assert relation==0 and size>=32+c.sizeof(GA) and off+size<=len(raw)
        count=int.from_bytes(raw[off+30:off+32],"little")
        for j in range(count):
            pos=off+32+j*c.sizeof(GA);g=GA.from_buffer_copy(raw[pos:pos+c.sizeof(GA)])
            if g.Group==0 and int(g.Mask)&pm.value:cores.append(int(g.Mask)&pm.value)
        off+=size
    return cores
def placement(pid,log,trial):
    deadline=time.monotonic()+5
    while True:
        raw=log.read_text(errors="replace")
        tids={role:{int(n) for r,n in re.findall(r"WBD_WINDOWS_RUST_NATIVE_WORKER_TID role=(TX|RX) tid=(\d+)",raw) if r==role} for role in ("TX","RX")}
        if all(len(v)==1 for v in tids.values()):break
        if time.monotonic()>=deadline:raise RuntimeError("unique native worker TIDs not observed")
        time.sleep(.1)
    tids={k:next(iter(v)) for k,v in tids.items()}
    assert (tids["TX"]==tids["RX"])==(trial in ("w1","w1q")),tids
    hs={}
    try:
        for role,tid in tids.items():
            h=open_thread(0x0060,False,tid);require(h);hs[role]=h;assert thread_pid(h)==pid
        before={r:affinity(h) for r,h in hs.items()}
        masks=physical_masks(pid)
        if trial=="pin":
            assert c.sizeof(c.c_size_t)==8 and len(masks)>=2 and not (masks[0]&masks[1]),masks
            for role,mask in zip(("TX","RX"),masks[:2]):
                target=GA();target.Group=0;target.Mask=mask&-mask
                previous=GA();require(set_group(hs[role],c.byref(target),c.byref(previous)))
                assert affinity(hs[role])=={"group":0,"mask":int(target.Mask)}
        after={r:affinity(h) for r,h in hs.items()}
        if trial=="pin":assert not (after["TX"]["mask"]&after["RX"]["mask"])
        return {"pid":pid,"tids":tids,"physical_core_masks_group0":masks,"before":before,"after":after,"pinned":trial=="pin"}
    finally:
        for h in hs.values():close(h)
