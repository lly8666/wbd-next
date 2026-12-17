//go:build windows && wbd_v4_embedded_go
package realityfront
import ("testing";"unsafe")

// Compare independent Rust repr(C) cold ABI: not just the total size.
func TestPlan029V3ExactColdABIAndNegativeLimits(t *testing.T){
 if unsafe.Sizeof(v4WindowsNativeTCPControlV1{})!=48 ||
  unsafe.Offsetof(v4WindowsNativeTCPControlV1{}.Owner)!=8 ||
  unsafe.Offsetof(v4WindowsNativeTCPControlV1{}.LUID)!=32 ||
  unsafe.Offsetof(v4WindowsNativeTCPControlV1{}.Port)!=44{
  t.Fatal("native post-Apply TCP control Go/Rust repr(C) layout drift")
 }
 if unsafe.Sizeof(V4WindowsColdCIDR{})!=8 ||
  unsafe.Sizeof(v4WindowsColdSplitWireV1{})!=104 ||
  unsafe.Offsetof(v4WindowsColdSplitWireV1{}.CN)!=56 ||
  unsafe.Offsetof(v4WindowsColdSplitWireV1{}.Domains)!=88 ||
  unsafe.Offsetof(v4WindowsColdSplitWireV1{}.TCPSynthetic4)!=96 ||
  unsafe.Offsetof(v4WindowsColdSplitWireV1{}.TCPOwned)!=100{
  t.Fatalf("V3 ABI mismatch: row=%d split=%d",
   unsafe.Sizeof(V4WindowsColdCIDR{}),
   unsafe.Sizeof(v4WindowsColdSplitWireV1{}))
 }
 c:=V4WindowsColdSplitConfig{RouteMode:2,PhysicalIfIndex:14,
  InnerMTU:1280,DirectHard:16384,
  CN:[]V4WindowsColdCIDR{{Network:[4]byte{203,0,113,0},Bits:24}},
  Domains:[]byte("cn.example\n")}
 w,e:=c.wire()
 if e!=nil||w.Size!=104||w.Version!=3||w.CNCount!=1||w.CN==0||
  w.DomainsLength!=11||w.Domains==0{
  t.Fatalf("invalid C cold readback: %+v err=%v",w,e)
 }
 c.DirectHard=16385
 if _,e:=c.wire();e==nil{t.Fatal("unbounded hard quota")}
 c.DirectHard=16384;c.RouteMode=3
 if _,e:=c.wire();e==nil{t.Fatal("unknown mode")}
 c.RouteMode=2;c.TCPOwned=true
 if _,e:=c.wire();e==nil{t.Fatal("unowned empty TCP synthetic path admitted")}
 c.TCPSynthetic4=[4]byte{198,19,87,99}
 if _,e=c.wire();e==nil{
  t.Fatal("pre-Apply TCP arm must fail closed even with a synthetic IP")
 }
 c.TCPOwned=false
 w,e=c.wire()
 if e!=nil||w.TCPOwned!=0||w.TCPSynthetic4!=c.TCPSynthetic4{
  t.Fatal("post-Apply deferred TCP plan missing or prematurely armed",e)
 }
 c.RouteMode=2;c.InnerMTU=100
 if _,e:=c.wire();e==nil{t.Fatal("invalid native inner MTU")}
}

func TestPlan029PostApplyTCPDoesNotRequireAlwaysFalseLegacyDeviceApplied(t *testing.T){
 state:=V4WindowsScopedOwnerReadback{Generation:1,OwnerActive:true,
  DeviceBound:true,ProductApplied:false}
 if !plan029PostApplyOriginalOwnerReady(state){
  t.Fatal("original readback false ProductApplied deadlocked real post-Apply PREPARE")
 }
 state.OwnerActive=false
 if plan029PostApplyOriginalOwnerReady(state){t.Fatal("stopped owner permitted")}
 state.OwnerActive=true;state.DeviceBound=false
 if plan029PostApplyOriginalOwnerReady(state){t.Fatal("unbound device permitted")}
 state.DeviceBound=true;state.DeviceQuiesced=true
 if plan029PostApplyOriginalOwnerReady(state){t.Fatal("quiesced device permitted")}
 state.DeviceQuiesced=false;state.ServerSide=true
 if plan029PostApplyOriginalOwnerReady(state){t.Fatal("server side permitted")}
}

func TestWindowsNativeQoSColdOptions(t *testing.T){
 for _,c:=range []struct{mode string;qos ClientQoS;want uint32}{
  {"off",ClientQoS{},0},{"",ClientQoS{Priority:2},0},
  {"tls",ClientQoS{Priority:1,Scheduler:1},5},
  {"flows",ClientQoS{Priority:2,Scheduler:1},6},
 }{
  opts,err:=windowsNativeColdOptions(c.mode,c.qos)
  if err!=nil||opts!=c.want{t.Fatalf("packed %q %+v: got %d %v want %d",c.mode,c.qos,opts,err,c.want)}
 }
 if _,err:=windowsNativeColdOptions("tls",ClientQoS{Scheduler:2});err==nil{
  t.Fatal("unrecognized authenticated scheduler accepted")
 }
 if _,err:=windowsNativeColdOptions("invalid",ClientQoS{});err==nil{
  t.Fatal("invalid padding accepted as a native QoS flag")
 }
}
