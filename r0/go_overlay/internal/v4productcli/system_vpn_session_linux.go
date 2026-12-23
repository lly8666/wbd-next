//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"context"
	"encoding/hex"
	"fmt"
	"log"
	"net"
	"net/netip"
	"os"
	"os/signal"
	"runtime"
	"strings"
	"syscall"
	"time"

	"github.com/lly8666/wobuzhidao/internal/faketcp"
)

type systemVPNRequest struct {
	socket string
	uid int
}

func (r systemVPNRequest) enabled() bool { return r.socket != "" }

func (r systemVPNRequest) validate(c config) error {
	if r.socket == "" && r.uid == 0 { return nil }
	const prefix = "wbd-vpnfd-"
	nonce := strings.TrimPrefix(r.socket,prefix)
	if !strings.HasPrefix(r.socket,prefix) || len(nonce)!=24 || nonce!=strings.ToLower(nonce) {
		return fmt.Errorf("invalid private Android VPN session name")
	}
	if _,err:=hex.DecodeString(nonce);err!=nil {return fmt.Errorf("invalid private Android VPN session name")}
	if runtime.GOOS!="android" || os.Geteuid()!=0 || c.role!="client" || c.gameLanes!=0 ||
		!c.autoIP || !c.tlsVerifyServer || c.androidRoot.handle==0 || c.androidRoot.enabled() ||
		c.rotationInterval!=0 || c.tunFqMaxrateMbps!=0 || r.uid<10000 || r.uid%100000<10000 || r.uid%100000>=20000 {
		return fmt.Errorf("development system VPN requires authorized Android client Root, ordinary app UID, verified TLS/automatic Normal lease and one selected physical network")
	}
	return nil
}

func runSystemVPNNormal(c config, ifindex uint32, publicMSS uint16) error {
	ctx,stop:=signal.NotifyContext(context.Background(),os.Interrupt,syscall.SIGTERM)
	defer stop()
	ctx,cancel:=context.WithCancel(ctx)
	defer cancel()
	listener,err:=net.ListenUnix("unixpacket",&net.UnixAddr{Name:"@"+c.systemVPN.socket,Net:"unixpacket"})
	if err!=nil{return err}
	defer listener.Close()
	if err=listener.SetDeadline(time.Now().Add(25*time.Second));err!=nil{return err}
	stopAccept:=context.AfterFunc(ctx,func(){_ = listener.Close()})
	log.Print("WBD_ANDROID_SYSTEM_VPN_PEER_READY")
	peer,err:=listener.AcceptUnix()
	stopAccept()
	if err!=nil{return err}
	defer peer.Close()
	_ = listener.Close()
	if err=confirmSystemTunPeer(peer,uint32(c.systemVPN.uid));err!=nil{return err}
	c.systemVPNPeer=peer
	c.systemVPNCancel=cancel
	raw,err:=openOriginalClientColdEndpoint(c,c.localPort)
	if err!=nil{return err}
	defer raw.Close()
	emit:=func(seg faketcp.Segment)error {
		if seg.Flags&faketcp.FlagSYN!=0 {
			wire:=faketcp.MarshalSegment(seg,1,faketcp.PacketPersonaLegacy)
			parsed,e:=faketcp.ParseOuterTCP(wire)
			if e!=nil||!parsed.MSSSet||parsed.MSS!=publicMSS{return fmt.Errorf("original V4 SYN MSS differs")}
		}
		_,e:=raw.WriteSegment(seg)
		return e
	}
	connected:=false
	return runClient(ctx,c,ifindex,nil,raw,emit,false,&connected)
}

func acquireSystemVPN(c config, ctx context.Context, lease string, mss,clientLimit,serverLimit uint16) (*ownedTun,error) {
	p,err:=netip.ParsePrefix(lease)
	if err!=nil||!p.Addr().Is4()||p.Bits()!=32{return nil,fmt.Errorf("invalid authenticated system VPN lease")}
	if err:=checkExpectedClientLeaseBeforeOS(c.expectedLease4,p.Addr());err!=nil{return nil,err}
	iface,err:=net.InterfaceByName(c.rawInterface)
	if err!=nil{return nil,err}
	deviceMTU,err:=originalNativeDeviceMTU(c,iface.MTU)
	if err!=nil{return nil,err}
	limit:=min(clientLimit,serverLimit)
	if limit==0{return nil,fmt.Errorf("missing authenticated record limit")}
	_,mtu,err:=deriveOuterMTUBudget(c.outerMTU,deviceMTU,mss,limit,c.fecMode,false,configOuterIPv6(c),false)
	if err!=nil{return nil,err}
	peer:=c.systemVPNPeer
	deadline,ok:=ctx.Deadline()
	if !ok{deadline=time.Now().Add(8*time.Second)}
	if err=peer.SetDeadline(deadline);err!=nil{return nil,err}
	offer:=fmt.Sprintf("WBDVPN1 %s %d",p,mtu)
	if _,err:=peer.Write([]byte(offer));err!=nil{return nil,err}
	source,err:=receiveSystemTunFD(peer,uint32(c.systemVPN.uid))
	if err!=nil{return nil,err}
	defer source.Close()
	name,err:=systemTunName(source)
	if err!=nil{return nil,err}
	actual,err:=androidReadOwnedTunIPv4(name)
	if err!=nil||actual!=p{return nil,fmt.Errorf("system VPN TUN address differs from authenticated lease")}
	applied,err:=androidReadOwnedTunMTU(name)
	if err!=nil||applied!=mtu{return nil,fmt.Errorf("system VPN TUN MTU differs from authenticated budget")}
	tun,err:=adoptSystemTun(source,name,lease,mtu)
	if err!=nil{return nil,err}
	if err=peer.SetDeadline(time.Time{});err!=nil{_ = tun.Close();return nil,err}
	if _,err=peer.Write([]byte("A"));err!=nil{_ = tun.Close();return nil,err}
	// Closing the authorized app's control socket also stops the native owner.
	go func(){var stop [1]byte;_,_=peer.Read(stop[:]);c.systemVPNCancel()}()
	return tun,nil
}
