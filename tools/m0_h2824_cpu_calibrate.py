"""Cold single-thread calibration; NOT a product performance benchmark."""
import hashlib
import json
import os
import pathlib
import platform
import time

def measure():
    model=platform.processor()
    if os.name=="nt":
        import winreg
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,r"HARDWARE\DESCRIPTION\System\CentralProcessor\0") as k:
            model=winreg.QueryValueEx(k,"ProcessorNameString")[0].strip()
    else:
        values=[l.split(":",1)[1].strip() for l in pathlib.Path("/proc/cpuinfo").read_text().splitlines() if l.startswith("model name")]
        if values:model=values[0]
    buf=bytes(1024*1024)
    hashlib.sha256(buf).digest()
    runs=[]
    for _ in range(3):
        wall=time.perf_counter();cpu=time.process_time();n=0
        while time.perf_counter()-wall<.35:
            hashlib.sha256(buf).digest();n+=1
        elapsed=time.perf_counter()-wall;used=time.process_time()-cpu
        runs.append({"mib":n,"wall_s":elapsed,"cpu_s":used,"wall_mib_s":n/elapsed,"cpu_mib_s":n/used if used else None})
    return {"model":model,"logical_cpus":os.cpu_count(),"affinity":sorted(os.sched_getaffinity(0)) if hasattr(os,"sched_getaffinity") else None,"python":platform.python_version(),"hash_backend":hashlib.sha256.__module__,"runs":runs}

if __name__=="__main__":print(json.dumps(measure()))
