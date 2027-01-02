package main
import("regexp";"strings";"sync")
type evidence struct{mu sync.Mutex;paired,owner,drained,stopped bool;gen string}
var freshOwner=regexp.MustCompile(`^WBD_DUAL_RUST_TCP_OWNER_START generation=([0-9]+) server=false mtu=[0-9]+ carrier=normal$`)
var ownerStop=regexp.MustCompile(`^WBD_DUAL_RUST_TCP_OWNER_STOP generation=([0-9]+)( .*)?$`)
func(e *evidence)observe(line string){
 e.mu.Lock();defer e.mu.Unlock()
 if strings.Contains(line,"WBD_DUAL_RUST_TCP_SELECTED role=client paired=1"){e.paired=true}
 if m:=freshOwner.FindStringSubmatch(line);len(m)==2{e.owner=true;e.gen=m[1]}
 if m:=ownerStop.FindStringSubmatch(line);len(m)==3&&m[1]==e.gen{e.stopped=true}
 if strings.Contains(line,"V4_PUBLIC_NATIVE_STOP_DRAINED role=client"){e.drained=true}
}
func(e *evidence)read()(bool,bool,bool){e.mu.Lock();defer e.mu.Unlock();return e.paired,e.owner,e.drained&&e.stopped}
