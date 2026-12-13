"""Cold calibration, no concurrent load, no runner exclusion."""
import hashlib,time,platform,os
def measure():
    block=b"x"*(1024*1024)
    samples=[]
    for _ in range(3):
        start=time.perf_counter();cpu=time.process_time();n=0
        while time.perf_counter()-start<.35:
            hashlib.sha256(block).digest();n+=1
        wall=time.perf_counter()-start
        samples.append(dict(mib=n,wall_s=wall,cpu_s=time.process_time()-cpu,mib_per_s=n/wall))
    return dict(platform=platform.platform(),processor=platform.processor(),logical_cpus=os.cpu_count(),samples=samples)
