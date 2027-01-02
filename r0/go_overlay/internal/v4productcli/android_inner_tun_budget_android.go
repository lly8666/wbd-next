//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
 "fmt"
 "net/netip"
 "os"
)

// The rootless entry owns the verified effective virtual outer-link MTU and
// supplies it here. Only a genuinely observed further underlay bound belongs in c; otherwise leave it zero.
// This is the original system_vpn_session_linux.go budget, without duplicated
// transport arithmetic or any alternative authenticated session path.
func NewAndroidInnerTunProvider(c config, outerLinkMTU int, platform AndroidInnerTunPlatform)(*AndroidInnerTunProvider,error){
 if platform==nil{return nil,fmt.Errorf("missing Android system VPN owner")}
 return &AndroidInnerTunProvider{
  platform:platform,
  budget:func(lease netip.Prefix,mss,clientLimit,serverLimit uint16)(int,error){
   if err:=checkExpectedClientLeaseBeforeOS(c.expectedLease4,lease.Addr());err!=nil{return 0,err}
   deviceMTU,err:=originalNativeDeviceMTU(c,outerLinkMTU)
   if err!=nil{return 0,err}
   limit:=min(clientLimit,serverLimit)
   if limit==0{return 0,fmt.Errorf("missing authenticated record limit")}
   _,mtu,err:=deriveOuterMTUBudget(c.outerMTU,deviceMTU,mss,limit,c.fecMode,false,configOuterIPv6(c),false)
   return mtu,err
  },
  inspect:func(source *os.File,lease netip.Prefix,mtu int)(string,error){
   name,err:=systemTunName(source)
   if err!=nil{return "",err}
   actual,err:=androidReadOwnedTunIPv4(name)
   if err!=nil{return "",err}
   if actual!=lease{return "",fmt.Errorf("system VPN TUN address differs from authenticated lease")}
   applied,err:=androidReadOwnedTunMTU(name)
   if err!=nil{return "",err}
   if applied!=mtu{return "",fmt.Errorf("system VPN TUN MTU differs from authenticated budget")}
   return name,nil
  },
 },nil
}
