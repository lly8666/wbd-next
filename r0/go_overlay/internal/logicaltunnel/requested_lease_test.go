package logicaltunnel

import (
	"net/netip"
	"testing"
)

func TestPrivateRequestedLeaseTransition(t *testing.T) {
	pool:=netip.MustParsePrefix("10.66.0.0/16")
	reg,err:=NewLeaseRegistry(pool,8)
	if err!=nil{t.Fatal(err)}
	a,b:=InstallationID{1},InstallationID{2}
	owner,other:=DerivedTunnelID("account",a),DerivedTunnelID("account",b)
	next:=netip.MustParseAddr("10.67.0.42")
	one,two:=[16]byte{1},[16]byte{2}
	if l,e:=reg.AcquireRequested("account",a,owner,next,one);e!=nil||l.Config.Address4!="10.67.0.42/32" {
		t.Fatalf("fixed preference not honored: %q, %v",l.Config.Address4,e)
	}
	if _,e:=reg.AcquireRequested("account",b,other,next,one);e!=ErrLeaseAddressInUse {t.Fatalf("expected conflict: %v",e)}
	if _,e:=reg.AcquireRequested("account",a,owner,netip.Addr{},one);e!=ErrLeaseAddressChangeWhileActive {t.Fatalf("expected active lease protection: %v",e)}
	l,e:=reg.AcquireRequested("account",a,owner,netip.Addr{},two)
	p,parseErr:=netip.ParsePrefix(l.Config.Address4)
	if e!=nil||parseErr!=nil||!pool.Contains(p.Addr()){t.Fatalf("new cold epoch should pick pool: %v, %v",l,e)}
	if _,e:=reg.AcquireRequested("account",b,other,next,one);e!=nil{t.Fatalf("previous fixed claim was not released: %v",e)}
}
