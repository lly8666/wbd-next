"""H3087 test-fixture header witnesses; never upload payloads or raw logs."""
from collections import defaultdict
from contextlib import contextmanager
import math
from pathlib import Path
import re
import subprocess
import time

LINE = re.compile(
    r"(?P<t>\d+\.\d+).*?\bIP\s+(?P<src>\d+\.\d+\.\d+\.\d+)\.(?P<sp>\d+)"
    r"\s+>\s+(?P<dst>\d+\.\d+\.\d+\.\d+)\.(?P<dp>\d+):\s+Flags\s+\[(?P<f>[^]]*)]"
    r"(?P<details>.*), length (?P<n>\d+)"
)


def series(log, role):
    flows = defaultdict(list)
    kernel_drops = None
    with log.open(encoding="utf-8",errors="replace") as f:
        for line in f:
            m = LINE.search(line)
            if not m:
                k = re.search(r"(\d+) packets dropped by kernel",line)
                if k:
                    kernel_drops = int(k[1])
                continue
            sp,dp = int(m["sp"]),int(m["dp"])
            outer = 443 in (sp,dp) and "10.248.82.2" in (m["src"],m["dst"])
            port = 443 if outer else next((i for i in (46049,46053,46069) if i in (sp,dp)),0)
            if not port:
                continue
            up = dp == port
            flow = (port,"up" if up else "down",sp if up else dp)
            seq = re.search(r"\bseq (\d+)",m["details"])
            ack = re.search(r"\back (\d+)",m["details"])
            win = re.search(r"\bwin (\d+)",m["details"])
            flows[flow].append((float(m["t"]),int(m["n"]),int(seq[1]) if seq else None,
               int(ack[1]) if ack else None,int(win[1]) if win else None,m["f"]))
    rows = []
    packs = []
    for (port,direction,flow), packets in sorted(flows.items()):
        bins = defaultdict(lambda:[0,0,0])
        low = latest_ack = first_seq = None
        intervals = []
        spans = []
        data = first = prev = duplicates = ack_changes = zw = resets = 0
        for t,n,s,a,w,flags in packets:
            ix = math.floor(t*4)
            q = bins[ix]
            q[1] += 1 if n else 0
            q[2] += 0 if n else 1
            resets += ("R" in flags)
            if a is not None:
                ack_changes += a!=latest_ack
                latest_ack = a
                zw += w==0
            if not n:
                continue
            q[0] += n
            data += n
            if prev:
                spans.append(t-prev)
            first = first or t
            prev = t
            if s is not None:
                first_seq = s if first_seq is None else first_seq
                v = (s-first_seq+(1<<31))%(1<<32)-(1<<31)
                intervals.append((v,v+n))
        for x,y in sorted(intervals):
            if low is not None and x < low:
                duplicates += min(low,y)-x
            low = max(low,y) if low is not None else y
        if data>=4096:
            rows.append({"listen_port":port,"flow_port":flow,"dir":direction,
                         "payload_bytes_in_headers":data,"overlapping_seq_bytes":duplicates,
                         "ack_value_changes":ack_changes,"zero_window_packets":zw,"rst":resets,
                         "first_data_epoch":round(first,4),"last_data_epoch":round(prev,4),
                         "max_data_gap_ms":round(1000*max(spans,default=0),3),
                         "bins_250ms":[[i,*q] for i,q in sorted(bins.items())]})
        packs.append((port,data))
    return {"role":role,"capture_kernel_drops":kernel_drops,"flows":rows,
            "data_bytes_at_tap":sum(y for _,y in packs),"sockets_with_any_data":sum(y>0 for _,y in packs)}


@contextmanager
def witnesses(dirpath, mode, specs):
    rows, active = [],[]
    script = r"""iface=$1; shift
tcpdump -i "$iface" -l -q -tt -nn -S -s 128 -B 8192 "$@" &
pid=$!
trap 'kill -INT "$pid" 2>/dev/null || :; wait "$pid" || :' EXIT
IFS= read -r stop || :
"""
    # -q emits payload lengths but omits seq/ack. Use the normal text format
    # for correct TCP metadata; no -A/-X or raw capture file.
    script = script.replace("-l -q -tt","-l -tt")
    try:
        for label,cmd,iface,expr in specs:
            log=dirpath/f"{mode}-{label}-headers.private"
            log.touch()
            with log.open("w",encoding="utf-8") as f:
                proc=subprocess.Popen(cmd("sh","-c",script,"h3087",iface,expr),
                       stdin=subprocess.PIPE,stdout=f,stderr=subprocess.STDOUT)
            active.append((label,log,proc))
            for _ in range(50):
                if "listening on" in log.read_text(encoding="utf-8",errors="replace"):
                    break
                if proc.poll() is not None:
                    raise RuntimeError("header_capture_start_failed")
                time.sleep(.12)
            else:
                raise RuntimeError("header_capture_start_timeout")
        yield rows
    finally:
        for label,log,proc in active:
            if proc.stdin:
                proc.stdin.close()
            try:
                proc.wait(timeout=7)
            except subprocess.TimeoutExpired:
                proc.terminate()
                proc.wait(timeout=4)
            rows.append(series(log,label))
            log.unlink(missing_ok=True)
