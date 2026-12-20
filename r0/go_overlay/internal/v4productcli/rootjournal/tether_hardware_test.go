package rootjournal

import (
 "fmt"
 "path/filepath"
 "strings"
 "testing"
)

func TestH3097MaskedDoesNotProveActiveHALStopped(t *testing.T){
 masked:=ReadTetherHALView("Hardware offload:\nOffload disabled\n")
 started:=ReadTetherHALView("Hardware offload:\nOffload HALs started\n")
 if TetherHardwareObservation(masked,1)!=TetherHardwareActive ||
  TetherHardwareAllowsCapture(masked,1,true,true) ||
  TetherHardwareAllowsCapture(masked,-1,false,true) ||
  TetherHardwareAllowsCapture(started,2,true,true) {
  t.Fatal("an active or unobserved HAL cannot be treated as stopped after a settings change")
 }
 if !TetherHardwareAllowsCapture(masked,2,false,true) ||
   !TetherHardwareAllowsCapture(TetherHALView{},0,false,true) ||
   !TetherHardwareAllowsCapture(masked,-1,true,true) ||
   TetherHardwareAllowsCapture(masked,2,true,false) {
  t.Fatal("verified software mode, optional dump fallback, or disabled preference invariant wrong")
 }
}

func TestH3097ArmsFuturePauseWithoutClaimingAndRestores(t *testing.T){
 active:=TetherHardwareActive
 value:="null"
 run:=func(args ...string)(string,error){
  switch strings.Join(args," "){
  case "get global tether_offload_disabled":return value,nil
  case "put global tether_offload_disabled 1":value="1";return "",nil
  case "delete global tether_offload_disabled":value="null";return "",nil
  default:return "",fmt.Errorf("unowned settings call %v",args)
  }
 }
 where:=filepath.Join(t.TempDir(),"owned",tetherOffloadJournal)
 if _,e:=NewTetherOffload(run,where,false);e==nil||value!="null"{t.Fatal("legacy preflight should remain strict")}
 o,e:=ArmTetherOffload(run,where,active)
 if e!=nil||o==nil||!o.Changed()||value!="1"{t.Fatalf("future setting not armed: %q %v",value,e)}
 masked:=ReadTetherHALView("Offload disabled")
 if TetherHardwareAllowsCapture(masked,1,false,value=="1"){t.Fatal("arm promised stop")}
 if !TetherHardwareAllowsCapture(masked,0,false,value=="1"){t.Fatal("refused independently verified Stop")}
 if e=o.Stop(true);e!=nil||value!="null"{t.Fatalf("exact unset setting not restored: %q %v",value,e)}
 if _,e=ArmTetherOffload(run,where,TetherHardwareUnobserved);e==nil||value!="null"{t.Fatal("mutated setting for unidentified platform state")}
}
