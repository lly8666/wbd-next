package main
import "testing"
func TestObservedOriginalStopSameGeneration(t *testing.T){
 var e evidence
 e.observe("2027/01/02 17:54:39 WBD_DUAL_RUST_TCP_SELECTED role=client paired=1")
 e.observe("WBD_DUAL_RUST_TCP_OWNER_START generation=1 server=false mtu=1279 carrier=normal")
 e.observe("WBD_DUAL_RUST_TCP_OWNER_STOP generation=2 flows_and_sockets_dropped=1 carrier=normal")
 e.observe("2027/01/02 17:54:45 V4_PUBLIC_NATIVE_STOP_DRAINED role=client")
 p,o,s:=e.read()
 if !p||!o||s{t.Fatalf("wrong generation authorized Stop: %t/%t/%t",p,o,s)}
 e.observe("WBD_DUAL_RUST_TCP_OWNER_STOP generation=1 flows_and_sockets_dropped=1 carrier=normal")
 p,o,s=e.read()
 if !p||!o||!s{t.Fatalf("actual same generation Stop rejected: %t/%t/%t",p,o,s)}
}
func TestOriginalTerminalWithoutStopDrainedIsIncomplete(t *testing.T){
 var e evidence
 e.observe("WBD_DUAL_RUST_TCP_OWNER_START generation=1 server=false mtu=1279 carrier=normal")
 e.observe("WBD_DUAL_RUST_TCP_OWNER_STOP generation=1 flows_and_sockets_dropped=1 carrier=normal")
 _,_,s:=e.read();if s{t.Fatal("owner STOP alone is not original Go drain")}
}
