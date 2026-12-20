package rootjournal

import "testing"

func TestH3096HardwarePauseDoesNotRejectItsOwnMaskedReadback(t *testing.T) {
 stopped := ReadTetherHALView("Hardware offload:\n  Offload HALs not started\n")
 masked := ReadTetherHALView("Hardware offload:\n  Offload disabled\n")
 running := ReadTetherHALView("Hardware offload:\n  Offload HALs started\n")
 idle := ReadTetherHALView("Upstream wanted: false\nCurrent upstream interface(s): null\nOffload disabled\n")
 ambiguous := ReadTetherHALView("Offload HALs started\nOffload disabled\n")
 falselyIdle := ReadTetherHALView("Upstream wanted: false\nCurrent upstream interface(s): rmnet1\nOffload disabled\n")
 if TetherHALInactive("Offload disabled") || !stopped.CanPrepare() || !masked.CanUseOwnedPause(stopped,true) {
  t.Fatal("owned disabled setting falsely rejected after verified stopped HAL")
 }
 if !idle.CanPrepare() || !masked.CanUseOwnedPause(idle,true) {
  t.Fatal("idle stock sharing could not be prepared for later connections")
 }
 if running.CanPrepare() || masked.CanPrepare() || falselyIdle.CanPrepare() || ambiguous.CanPrepare() ||
  masked.CanUseOwnedPause(running,true) || masked.CanUseOwnedPause(stopped,false) ||
  running.CanUseOwnedPause(stopped,true) || ambiguous.CanUseOwnedPause(stopped,true) {
  t.Fatal("unverified running or disabled HAL accepted as actually stopped")
 }
}

func TestH3096IPv6ForwardPolicyScope(t *testing.T) {
 p:=TetherPlan{Version:3,Slot:1,Tun:"wbd0",Downstream:"ap0",Subnet:"192.168.43.0/24",Lease:"10.66.0.2/32",DNSPort:50053}
 seen:=map[string]bool{}
 for _,c:=range p.commands(){
  if c.kind!="filter6"{continue}
  if len(c.args)!=11||c.args[0]!="FORWARD"||c.args[2]!="ap0"||c.args[8]!="REJECT"{t.Fatal(c)}
  seen[c.args[1]]=true
 }
 if !seen["-i"]||!seen["-o"]||len(seen)!=2{t.Fatal(seen)}
 p.Version=2
 for _,c:=range p.commands(){if c.kind=="filter6"{t.Fatal("old journal must not claim new rules")}}
}
