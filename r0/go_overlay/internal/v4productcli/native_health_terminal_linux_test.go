//go:build linux && cgo && wbd_v4_embedded_go
package v4productcli
import (
    "testing"
    "errors"
    "github.com/lly8666/wobuzhidao/internal/realityfront"
)
func TestPlan027NativeColdReconnectOnlyOnAuthenticated90sDead(t *testing.T){
    // Rust native Stop must complete before old Go TUN closes. All Normal
    // modes (not just Auto) retain it for the next original TLS generation.
    for _,mode:=range []realityfront.FecV2Mode{
        realityfront.FecV2Off,realityfront.FecV2Fixed,realityfront.FecV2Auto,
    }{
        closeAfterStop:=productNativeCleanup(config{fecMode:mode},nil)
        if closeAfterStop==nil||closeAfterStop()!=nil{
            t.Fatalf("Normal mode %s failed cold retained TUN cleanup",mode)
        }
    }
    for _,p:=range []realityfront.V4PublicLoopPulse{
        {TxErrors:1,TxRecords:32},
        {TxErrors:500,TxRecords:1500,RxErrors:17},
        {TxRecords:10,RxErrors:1},
    } {
        if publicNativeHealthDead(p){
            t.Fatal("transient local kernel error triggered cold TLS reconnect")
        }
    }
    if !publicNativeHealthDead(realityfront.V4PublicLoopPulse{
        AuthenticatedPeerDead:true,TxErrors:1}){
        t.Fatal("actual Rust authenticated peer Health timeout must reconnect")
    }
}

func TestH3357LocalWorkerTerminalDistinctFromAuthenticatedPeerDeath(t *testing.T){
    for _,p:=range []realityfront.V4PublicLoopPulse{
        {TxErrors:1000,RxErrors:99,AuthenticatedPeerPreDead:true},
        {RxRecords:0,TxRecords:0},
    }{
        if publicNativeTerminalError(p)!=nil{t.Fatal("not a real local worker terminal")}
    }
    local:=realityfront.V4PublicLoopPulse{NativeWorkersStopped:true,TxErrors:1}
    if publicNativeHealthDead(local)||!errors.Is(publicNativeTerminalError(local),errPublicNativeWorkersStopped)||
       !originalNativeTerminal(publicNativeTerminalError(local)){t.Fatal("actual local stop not distinct from peer death")}
    both:=realityfront.V4PublicLoopPulse{NativeWorkersStopped:true,AuthenticatedPeerDead:true}
    if !errors.Is(publicNativeTerminalError(both),errPublicNativePeerDead){t.Fatal("genuine Health death lost")}
    if originalNativeStopReceipt(nil)!=nil||!errors.Is(originalNativeStopReceipt(errors.New("join failed")),errOriginalNativeStopIncomplete){
        t.Fatal("Stop receipt must fence replacement")
    }
}
