"""Read-only actual native CLI memory sampler for Windows H3357 rotation fixtures.

Call sample(win, out, ready, retired, label) only on the exact existing
subprocess.Popen (no new owner, no working-set trim). The Popen process
handle prevents PID reuse; the Toolhelp snapshot is closed on every read.
"""
import ctypes as C
from ctypes import wintypes as W
import json
import pathlib
import time

class PMCEX(C.Structure):
    _fields_ = [
        ("cb", W.DWORD), ("PageFaultCount", W.DWORD),
        ("PeakWorkingSetSize", C.c_size_t), ("WorkingSetSize", C.c_size_t),
        ("QuotaPeakPagedPoolUsage", C.c_size_t), ("QuotaPagedPoolUsage", C.c_size_t),
        ("QuotaPeakNonPagedPoolUsage", C.c_size_t), ("QuotaNonPagedPoolUsage", C.c_size_t),
        ("PagefileUsage", C.c_size_t), ("PeakPagefileUsage", C.c_size_t),
        ("PrivateUsage", C.c_size_t),
    ]

class THREADENTRY32(C.Structure):
    _fields_ = [
        ("dwSize", W.DWORD), ("cntUsage", W.DWORD), ("th32ThreadID", W.DWORD),
        ("th32OwnerProcessID", W.DWORD), ("tpBasePri", W.LONG),
        ("tpDeltaPri", W.LONG), ("dwFlags", W.DWORD),
    ]

# x64 host and target are fixed by the stock Windows fixture. Keep the
# native layout explicit; never interpret a truncated/WOW64 MBI as valid.
class MBI(C.Structure):
    _fields_ = [("BaseAddress", C.c_void_p), ("AllocationBase", C.c_void_p),
                ("AllocationProtect", W.DWORD), ("PartitionId", W.WORD),
                ("RegionSize", C.c_size_t), ("State", W.DWORD),
                ("Protect", W.DWORD), ("Type", W.DWORD)]

class SYSINFO(C.Structure):
    _fields_ = [("arch_reserved", W.DWORD), ("page_size", W.DWORD),
                ("min_address", C.c_void_p), ("max_address", C.c_void_p),
                ("active_mask", C.c_size_t), ("processors", W.DWORD),
                ("processor_type", W.DWORD), ("granularity", W.DWORD),
                ("level", W.WORD), ("revision", W.WORD)]

_last_vm = {}

def query_regions(k, h):
    # Address-space metadata ONLY. No remote read, thread suspension,
    # working-set trimming, memory walk within heaps, or process injection.
    if C.sizeof(C.c_void_p) != 8 or C.sizeof(MBI) != 48 or MBI.RegionSize.offset != 24:
        raise RuntimeError("unexpected native x64 VirtualQueryEx layout")
    k.GetNativeSystemInfo.argtypes = [C.POINTER(SYSINFO)]
    k.GetNativeSystemInfo.restype = None
    k.VirtualQueryEx.argtypes = [W.HANDLE, C.c_void_p, C.POINTER(MBI), C.c_size_t]
    k.VirtualQueryEx.restype = C.c_size_t
    si = SYSINFO()
    k.GetNativeSystemInfo(C.byref(si))
    addr, upper = int(si.min_address), int(si.max_address)
    state_names = {0x1000:"commit", 0x2000:"reserve", 0x10000:"free"}
    type_names = {0x20000:"private", 0x40000:"mapped", 0x1000000:"image", 0:"none"}
    totals, allocations = {}, {}
    regions, started, error = 0, time.monotonic(), None
    # Bound the diagnostic's interference with the original echo loop.
    # An incomplete scan is explicitly unusable for total comparisons.
    while addr <= upper:
        if regions >= 100000 or time.monotonic()-started > .075:
            error = "metadata_scan_budget"; break
        m = MBI()
        n = k.VirtualQueryEx(h, C.c_void_p(addr), C.byref(m), C.sizeof(m))
        if n != C.sizeof(m):
            error = "VirtualQueryEx returned %d error %d"%(n,C.get_last_error()); break
        base, size = int(m.BaseAddress or 0), int(m.RegionSize)
        nxt = base+size
        if size <= 0 or base > addr or nxt <= addr:
            error = "nonprogressing address"; break
        regions += 1
        state = state_names.get(m.State, hex(m.State))
        kind = type_names.get(m.Type, hex(m.Type))
        # Keep reserve vs commit separate, because reserve does NOT explain
        # process PrivateUsage growth. Exclude MEM_FREE allocation buckets.
        key = state+"_"+kind
        totals[key] = totals.get(key,0)+size
        if state != "free":
            a = allocations.setdefault(int(m.AllocationBase or base),{})
            a[key] = a.get(key,0)+size
        addr = nxt
    return dict(complete=error is None, error=error, regions=regions,
        elapsed_ms=round((time.monotonic()-started)*1000,3), totals=totals,
        allocations=[dict(base=hex(a),bytes=b) for a,b in sorted(allocations.items())])

def sample(win, out, ready, retired, label="rotation"):
    if win.poll() is not None:
        raise RuntimeError("actual native CLI ended before memory sample")
    k = C.WinDLL("kernel32", use_last_error=True)
    ps = C.WinDLL("psapi", use_last_error=True)
    k.GetProcessId.argtypes = [W.HANDLE]
    k.GetProcessId.restype = W.DWORD
    k.GetProcessHandleCount.argtypes = [W.HANDLE, C.POINTER(W.DWORD)]
    k.GetProcessHandleCount.restype = W.BOOL
    ps.GetProcessMemoryInfo.argtypes = [W.HANDLE, C.POINTER(PMCEX), W.DWORD]
    ps.GetProcessMemoryInfo.restype = W.BOOL
    k.CreateToolhelp32Snapshot.argtypes = [W.DWORD, W.DWORD]
    k.CreateToolhelp32Snapshot.restype = W.HANDLE
    for fn in (k.Thread32First, k.Thread32Next):
        fn.argtypes = [W.HANDLE, C.POINTER(THREADENTRY32)]
        fn.restype = W.BOOL
    k.CloseHandle.argtypes = [W.HANDLE]
    k.CloseHandle.restype = W.BOOL
    h = W.HANDLE(int(win._handle))  # same actual owned Popen handle
    if k.GetProcessId(h) != win.pid:
        raise RuntimeError("native process handle identity mismatch")
    m = PMCEX()
    m.cb = C.sizeof(m)
    hc = W.DWORD()
    if not ps.GetProcessMemoryInfo(h, C.byref(m), m.cb):
        raise C.WinError(C.get_last_error())
    if not k.GetProcessHandleCount(h, C.byref(hc)):
        raise C.WinError(C.get_last_error())
    snapshot = k.CreateToolhelp32Snapshot(0x4, 0)  # TH32CS_SNAPTHREAD
    if snapshot == C.c_void_p(-1).value:
        raise C.WinError(C.get_last_error())
    count = 0
    try:
        x = THREADENTRY32()
        x.dwSize = C.sizeof(x)
        if not k.Thread32First(snapshot, C.byref(x)):
            raise C.WinError(C.get_last_error())
        while True:
            if x.th32OwnerProcessID == win.pid:
                count += 1
            x.dwSize = C.sizeof(x)
            if not k.Thread32Next(snapshot, C.byref(x)):
                if C.get_last_error() != 18:  # ERROR_NO_MORE_FILES
                    raise C.WinError(C.get_last_error())
                break
    finally:
        if not k.CloseHandle(snapshot):
            raise C.WinError(C.get_last_error())
    result = dict(
        ts_ns=time.time_ns(), mono_ns=time.monotonic_ns(), pid=win.pid,
        label=label, authenticated_ready_count=ready, exact_retired_count=retired,
        private_bytes=m.PrivateUsage, working_set_bytes=m.WorkingSetSize,
        peak_working_set_bytes=m.PeakWorkingSetSize, pagefile_bytes=m.PagefileUsage,
        quota_paged_bytes=m.QuotaPagedPoolUsage, quota_nonpaged_bytes=m.QuotaNonPagedPoolUsage,
        handles=hc.value, threads=count,
    )
    with (pathlib.Path(out) / "h3363-native-memory.jsonl").open("a", encoding="utf-8") as f:
        f.write(json.dumps(result, separators=(",", ":"))+"\n")
    key = (win.pid, str(out))
    old = _last_vm.get(key)
    phase = (label,ready,retired)
    # One snapshot per phase/rotation transition, not every echo packet.
    # Also capture meaningful growth during no-app cooldown even if no new
    # generation was observed; no sleep or extra application traffic.
    if old is None or phase != old[0] or abs(m.PrivateUsage-old[1]) >= 4*1024*1024:
        try:
            vm = query_regions(k,h)
        except (OSError,RuntimeError) as e:
            vm = dict(complete=False,error=repr(e))
        vm.update(ts_ns=result['ts_ns'],mono_ns=result['mono_ns'],pid=win.pid,label=label,
                  authenticated_ready_count=ready,exact_retired_count=retired,
                  private_bytes=m.PrivateUsage,working_set_bytes=m.WorkingSetSize)
        with (pathlib.Path(out)/'h3363-native-vm-regions.jsonl').open('a',encoding='utf-8') as f:
            f.write(json.dumps(vm,separators=(',',':'))+'\n')
        _last_vm[key]=(phase,m.PrivateUsage)
    return result
