from pathlib import Path
import sys
root=Path(sys.argv[1]).resolve()
def once(path,old,new):
    p=root/path
    s=p.read_text()
    assert s.count(old)==1,(path,old)
    p.write_text(s.replace(old,new))
# Precisely scoped experimental hook in the actual pinned legacy stream.
# Called while stream.mu is held; fixture callback is atomic-only.
once("internal/faketcp/bootstrap_stream.go","\treadDeadline  time.Time",
     "\th3428bReadDemand func(bool)\n\treadDeadline  time.Time")
once("internal/faketcp/bootstrap_stream.go","\t\tc.consumePendingFINLocked()\n\t} else if _, exists",
     "\t\tif c.h3428bReadDemand != nil { c.h3428bReadDemand(false) }\n\t\tc.consumePendingFINLocked()\n\t} else if _, exists")
once("internal/faketcp/bootstrap_stream.go","\t\tdeadline := c.readDeadline\n\t\tc.mu.Unlock()",
     "\t\tif c.h3428bReadDemand != nil { c.h3428bReadDemand(true) }\n\t\tdeadline := c.readDeadline\n\t\tc.mu.Unlock()")
(root/"internal/faketcp/h3428b_fixture_only.go").write_text("""package faketcp
// These methods exist only in the isolated test clone.
func (c *BootstrapStream) H3428BObserveReadDemand(f func(bool)) {
 c.mu.Lock(); defer c.mu.Unlock(); c.h3428bReadDemand=f
}
func (a *ClientAssociation) H3428BPendingSender() int { return a.sender.Pending() }
""")
# Exact place: original TLS completed, before writing protected request.
once("internal/realityfront/admission_v4.go","    if err:=guard.Rearm();err!=nil{return nil,err}\n    if err:=writeFull(client,wire);err!=nil{",
     """    if err:=guard.Rearm();err!=nil{return nil,err}
    // Isolated fixture opt-in only; production file remains unchanged.
    if gate,ok:=conn.(interface{ H3428BArmProtectedReplyGate() error });ok {
        if err:=gate.H3428BArmProtectedReplyGate();err!=nil{return nil,err}
    }
    if err:=writeFull(client,wire);err!=nil{""")
print("H3428B_STAGED_HOOKS_ONLY",root)
