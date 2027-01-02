#!/usr/bin/env python3
"""Install only the explicit virtual-lan Go experiment after exact M0 assembly.

Default Root/Linux/Windows assembly NEVER invokes this script. It changes only
the authorized temporary original-Go staging tree, not the frozen source.
"""
from pathlib import Path
import hashlib,sys
root=Path(__file__).resolve().parents[1]
legacy=Path(sys.argv[1]).resolve(strict=True)
def blob(b):return hashlib.sha1(b"blob "+str(len(b)).encode()+b"\0"+b).hexdigest()
def source(path,sha):
    p=legacy/path
    raw=p.read_bytes()
    assert blob(raw)==sha,(path,"unexpected original assembled blob",blob(raw))
    return p,raw.decode()
def once(s,old,new):
    assert s.count(old)==1,old
    return s.replace(old,new)
p,s=source("internal/faketcp/bootstrap_stream.go","426e765bddca1be0f74a3f0b22438c91ea1d52c4")
s=once(s,"\treadDeadline  time.Time","\tvirtualReadDemand func(bool)\n\treadDeadline  time.Time")
s=once(s,"\t\tc.consumePendingFINLocked()\n\t} else if _, exists",
       "\t\tif c.virtualReadDemand != nil { c.virtualReadDemand(false) }\n\t\tc.consumePendingFINLocked()\n\t} else if _, exists")
s=once(s,"\t\tdeadline := c.readDeadline\n\t\tc.mu.Unlock()",
       "\t\tif c.virtualReadDemand != nil { c.virtualReadDemand(true) }\n\t\tdeadline := c.readDeadline\n\t\tc.mu.Unlock()")
p.write_text(s)
p,s=source("internal/realityfront/admission_v4.go","d39c5b0a93b3862c4e1a1ae25e2f44aac3aac868")
s=once(s,"    if err:=guard.Rearm();err!=nil{return nil,err}\n    if err:=writeFull(client,wire);err!=nil{",
       """    if err:=guard.Rearm();err!=nil{return nil,err}
    // Only the explicit virtual carrier staging wrapper implements this.
    // Genuine TLS handshake already completed; no alternate admission.
    if gate,ok:=conn.(interface{ H3448ArmProtectedReplyGate() error });ok {
        if err:=gate.H3448ArmProtectedReplyGate();err!=nil{return nil,err}
    }
    if err:=writeFull(client,wire);err!=nil{""")
p.write_text(s)
for name in ("virtual_cold_linux.go","virtual_cold_gate_linux.go"):
    dst=legacy/"internal/faketcp"/name
    assert not dst.exists(),dst
    dst.write_bytes((root/"r0/go_overlay/internal/faketcp"/name).read_bytes())
print("H3448_ACTUAL_PINNED_GO_VIRTUAL_STAGE PASS: explicit tag wbd_virtual_lan_m4_experiment required")
