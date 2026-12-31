//go:build linux && cgo && wbd_v4_embedded_go

package realityfront

import (
    "context"
    "errors"
    "net"
    "os"
    "testing"
)

// A cold admission can fail before any native Prepare. Closing that actual
// constructed product must not manufacture STOP_INCOMPLETE or touch a shared TUN.
func TestH3358NeverStartedNormalProductCloseIsNoOwner(t *testing.T){
    iface,err:=net.InterfaceByName("lo")
    if err!=nil{t.Fatal(err)}
    acquired,cleaned:=0,0
    p,err:=NewV4LinuxClientProduct(V4LinuxClientProductConfig{
        NetworkInterface:iface.Name,NetworkIfIndex:uint32(iface.Index),
        AcquireAuthenticatedTun:func(context.Context,string,uint16,uint16,uint16)(*os.File,string,error){
            acquired++;return nil,"",errors.New("unexpected TUN acquisition")
        },
        CleanupOwnedNetwork:func()error{cleaned++;return errors.New("unexpected external cleanup")},
    })
    if err!=nil{t.Fatal(err)}
    for i:=0;i<2;i++{if err:=p.Close();err!=nil{t.Fatal(err)}}
    if !p.stopped||acquired!=0||cleaned!=0{t.Fatalf("unexpected cold ownership: stopped=%t acquired=%d cleaned=%d",p.stopped,acquired,cleaned)}
    // Exactly one populated owner/session is an inconsistent state, never
    // an authorized no-owner receipt. No native calls on fake test handles.
    for _,partial:=range []*V4LinuxClientProduct{
        {owner:&v4EmbeddedNativeBridge{}},
        {session:&V4ClientSession{}},
    }{
        if err:=partial.Close();!errors.Is(err,ErrAdmissionUnsupported)||partial.stopped{t.Fatalf("partial owner accepted: %v",err)}
    }
}
