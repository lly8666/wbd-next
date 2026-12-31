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
    return result
