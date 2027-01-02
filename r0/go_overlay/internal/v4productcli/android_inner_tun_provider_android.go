//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
 "context"
 "errors"
 "fmt"
 "net/netip"
 "os"
 "sync"
)

// AndroidInnerTunPlatform creates a system VPN TUN using the already-authorized
// normal app. Establish transfers exactly one independent Go-owned descriptor.
// Close releases only that Java owner, and is idempotent.
type AndroidInnerTunPlatform interface {
 Establish(context.Context, netip.Prefix, int) (*os.File,error)
 Readback(context.Context,string)(netip.Prefix,int,error)
 Close() error
}

// AndroidInnerTunProvider is one session's post-auth-only inner TUN provider.
// It isn't an authentication gate, carrier, route selector, or native owner.
// Its production caller invokes AcquireAuthenticatedTun at the existing real
// authentication boundary. Close follows the original Rust owner/shared-reader drain.
type AndroidInnerTunProvider struct {
 mu sync.Mutex
 platform AndroidInnerTunPlatform
 budget func(netip.Prefix,uint16,uint16,uint16)(int,error)
 inspect func(context.Context,*os.File,netip.Prefix,int)(string,error)
 file *os.File
 appliedLease string
 appliedName string
 appliedMTU int
 closed bool
}

func (p *AndroidInnerTunProvider) AcquireAuthenticatedTun(ctx context.Context, authenticatedLease string, peerMSS,clientLimit,serverLimit uint16)(*os.File,string,error){
 p.mu.Lock()
 defer p.mu.Unlock()
 if p.closed||p.file!=nil{return nil,"",fmt.Errorf("Android inner TUN session is not available")}
 fail:=func(err error)(*os.File,string,error){
  return nil,"",errors.Join(err,p.closeLocked())
 }
 if err:=ctx.Err();err!=nil{return fail(err)}
 lease,err:=netip.ParsePrefix(authenticatedLease)
 if err!=nil||!lease.Addr().Is4()||lease.Bits()!=32{return fail(fmt.Errorf("invalid authenticated system VPN lease"))}
 mtu,err:=p.budget(lease,peerMSS,clientLimit,serverLimit)
 if err!=nil{return fail(err)}
 if err=ctx.Err();err!=nil{return fail(err)}
 p.file,err=p.platform.Establish(ctx,lease,mtu)
 if err!=nil{return fail(err)}
 if p.file==nil{return fail(fmt.Errorf("Android system VPN returned no TUN"))}
 if err=ctx.Err();err!=nil{return fail(err)}
 if _,err=p.file.Stat();err!=nil{return fail(err)}
 name,err:=p.inspect(ctx,p.file,lease,mtu)
 if err!=nil{return fail(err)}
 if name==""||len(name)>15{return fail(fmt.Errorf("invalid Android inner TUN name"))}
 if err=ctx.Err();err!=nil{return fail(err)}
 // Go retains this descriptor; native shared-reader/owner receives its own clone.
 p.appliedLease,p.appliedName,p.appliedMTU=lease.String(),name,mtu
 return p.file,name,nil
}

// Receipt exists only after exact FD-derived name and OS readback matched.
func (p *AndroidInnerTunProvider) Receipt()(lease,name string,mtu int,ok bool){
 p.mu.Lock();defer p.mu.Unlock()
 if p.file==nil||p.closed{return "","",0,false}
 return p.appliedLease,p.appliedName,p.appliedMTU,true
}

// Close is installed as CleanupOwnedNetwork after the original owner Stop.
// On failure before native attach the same callback also reclaims both copies.
func (p *AndroidInnerTunProvider) Close()error{
 if p==nil{return nil}
 p.mu.Lock();defer p.mu.Unlock()
 return p.closeLocked()
}
func (p *AndroidInnerTunProvider) closeLocked()error{
 p.closed=true
 var err error
 if p.file!=nil{err=p.file.Close();p.file=nil}
 if p.platform!=nil{err=errors.Join(err,p.platform.Close())}
 return err
}

// Rootless readback uses the public Android interface API on the same
// authorized OS owner; ordinary app netlink enumeration is denied by Android.
// The exact TUN name still comes directly from the transferred kernel FD.
func verifyAndroidInnerTunReadback(ctx context.Context,platform AndroidInnerTunPlatform, source *os.File, lease netip.Prefix, mtu int, kernelName func(*os.File)(string,error))(string,error){
 name,err:=kernelName(source)
 if err!=nil{return "",err}
 if name==""||len(name)>15{return "",fmt.Errorf("invalid Android inner TUN name")}
 actual,applied,err:=platform.Readback(ctx,name)
 if err!=nil{return "",err}
 if actual!=lease{return "",fmt.Errorf("system VPN TUN address differs from authenticated lease")}
 if applied!=mtu{return "",fmt.Errorf("system VPN TUN MTU differs from authenticated budget")}
 return name,nil
}
