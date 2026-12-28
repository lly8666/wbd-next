//go:build windows

package windowsclient

import (
	"context"
	"errors"
	"net/netip"
	"path/filepath"
	"testing"
	"unsafe"

	"github.com/lly8666/wobuzhidao/internal/faketcp"
)

func TestIPv6WindowsPhysicalRouteLayoutAndScope(t *testing.T) {
	var n n4IPv6NeighborRow
	if unsafe.Sizeof(n) != 88 || unsafe.Offsetof(n.InterfaceIndex) != 28 ||
		unsafe.Offsetof(n.InterfaceLuid) != 32 || unsafe.Offsetof(n.PhysicalAddress) != 40 ||
		unsafe.Offsetof(n.PhysicalAddressLength) != 72 || unsafe.Offsetof(n.State) != 76 ||
		unsafe.Offsetof(n.ReachabilityTime) != 84 || unsafe.Sizeof(n4ForwardRow{}) != 104 {
		t.Fatal("netioapi MIB_IPNET_ROW2 / MIB_IPFORWARD_ROW2 layout")
	}
	peer := netip.MustParseAddr("fd42:1:2:3:4:5:6:7")
	local := netip.MustParseAddr("fd42:3:2:1:4:5:6:7")
	gateway := netip.MustParseAddr("fe80::ab")
	src := n4IPv6Sockaddr(local, 17)
	if n4IPv6Address(src) != local || src.Data[5] != 0 {
		t.Fatal("unscoped source truncated or zoned")
	}
	row := n4ForwardRow{Index: 17, NextHop: n4IPv6Sockaddr(netip.IPv6Unspecified(), 17)}
	r, err := n4SelectedIPv6Route(peer, 17, row, src)
	if err != nil || r.Source != local || r.Peer != peer || r.NextHop != peer {
		t.Fatalf("on-link: %#v %v", r, err)
	}
	row.NextHop = n4IPv6Sockaddr(gateway, 17)
	r, err = n4SelectedIPv6Route(peer, 17, row, src)
	if err != nil || r.NextHop != gateway || r.Peer != peer || row.NextHop.Data[5] != 17 {
		t.Fatalf("scoped NDP gateway: %#v %v", r, err)
	}
	if _, err = n4SelectedIPv6Route(peer, 18, row, src); err == nil {
		t.Fatal("different interface")
	}
	for _, bad := range []string{"::", "::1", "::ffff:192.0.2.2", "fe80::1", "ff02::1"} {
		if _, err = n4SelectedIPv6Route(netip.MustParseAddr(bad), 17, row, src); err == nil {
			t.Fatalf("invalid peer %s", bad)
		}
	}
}

func TestIPv6WindowsNoIPv4ServerEscapeExactWAL(t *testing.T) {
	id := n4TestConcreteNativeIdentity()
	cfg := Config{AdapterAlias: "WBD", StatePath: filepath.Join(t.TempDir(), "state.json"),
		Lease4: netip.MustParsePrefix("10.66.0.2/32"), TunnelMTU: 1369,
		Physical: PhysicalPath{InterfaceIndex: 14}, DNSServers4: []netip.Addr{netip.MustParseAddr("1.1.1.1")}}
	server := netip.MustParseAddr("fd42:3::7")
	plan, err := BuildNativeOuterNetworkPlan(cfg, server)
	if err != nil || plan.Server4.IsValid() || plan.UnderlayRoute.Prefix.Addr() != server || plan.TunnelMTU != cfg.TunnelMTU {
		t.Fatalf("native IPv6 identity: %#v %v", plan, err)
	}
	keys, err := n4NoWFPCompactRouteKeys(plan, id.WintunIndex)
	if err != nil || len(keys) != 3 || keys[0].Prefix.Bits() != 1 || keys[1].Prefix.Bits() != 1 || keys[2].Prefix.Addr() != cfg.DNSServers4[0] {
		t.Fatalf("capture-only batch: %+v %v", keys, err)
	}
	keys, err = n4NoWFPWithSyntheticTCPKey(keys, plan, netip.MustParseAddr("198.19.42.10"))
	if err != nil || len(keys) != 4 {
		t.Fatalf("TCP key: %+v %v", keys, err)
	}
	for _, k := range keys {
		if k.Interface != id.WintunIndex || k.NextHop != netip.IPv4Unspecified() || !k.Prefix.Addr().Is4() {
			t.Fatalf("foreign route: %+v", k)
		}
	}
	path := cfg.StatePath + ".routes"
	ctx := context.Background()
	backend := p029NewJournalRouteBackend()
	if err = n4NoWFPApplyRoutes(ctx, path, id, keys, backend); err != nil {
		t.Fatal(err)
	}
	altered := append([]NativeRouteKey(nil), keys...)
	altered[0].Interface = cfg.Physical.InterfaceIndex
	if err = n4NoWFPRecoverRoutes(ctx, path, id, altered, backend); !errors.Is(err, ErrN4JournalConflict) || backend.removes != 0 {
		t.Fatalf("accepted foreign capture %#v: %v", altered, err)
	}
	if err = n4NoWFPRecoverRoutes(ctx, path, id, keys, backend); err != nil || backend.removes != 4 || len(backend.present) != 0 {
		t.Fatalf("exact Stop: %v, removes=%d", err, backend.removes)
	}
	cfg.Physical.NextHop4 = netip.MustParseAddr("192.0.2.1")
	server4 := netip.MustParseAddr("203.0.113.55")
	plan, err = BuildNativeOuterNetworkPlan(cfg, server4)
	if err != nil {
		t.Fatal(err)
	}
	keys, err = n4NoWFPCompactRouteKeys(plan, id.WintunIndex)
	if err != nil || len(keys) != 4 || keys[0].Prefix != netip.PrefixFrom(server4, 32) || keys[0].Interface != 14 {
		t.Fatalf("IPv4 underlay escape changed: %+v %v", keys, err)
	}
}

func TestIPv6WindowsCaptureExactOwnedSuffixAndRecovery(t *testing.T) {
	id := n4TestConcreteNativeIdentity()
	plan, err := BuildNativeOuterNetworkPlan(Config{AdapterAlias: "WBD", StatePath: filepath.Join(t.TempDir(),"state.json"),
		Lease4: netip.MustParsePrefix("10.66.0.2/32"), TunnelMTU: 1369,
		Physical: PhysicalPath{InterfaceIndex: 14}, DNSServers4: []netip.Addr{netip.MustParseAddr("1.1.1.1")}}, netip.MustParseAddr("fd42:3::7"))
	if err != nil { t.Fatal(err) }
	keys,err:=n4NoWFPCompactRouteKeys(plan,id.WintunIndex)
	if err!=nil{t.Fatal(err)}
	keys,err=n4NoWFPAppendIPv6Capture(keys,id.WintunIndex)
	if err!=nil||len(keys)!=5{t.Fatalf("route batch: %v %v",keys,err)}
	for i,k:=range keys[3:]{
		row,e:=n4NoWFPIPv6RouteRow(k)
		if e!=nil||row.Index!=id.WintunIndex||row.Destination.Bits!=1||
			n4IPv6Address(row.Destination.Address)!=n4IPv6CaptureHalves[i].Addr()||
			n4IPv6Address(row.NextHop)!=netip.IPv6Unspecified(){
			t.Fatalf("native IPv6 capture row: %#v %v",row,e)
		}
	}
	bad:=append([]NativeRouteKey(nil),keys...)
	bad[4].Interface=plan.Physical.InterfaceIndex
	if err=n4NoWFPValidateRouteBatch(bad,id.WintunIndex);!errors.Is(err,ErrNetworkPlan){t.Fatalf("foreign IPv6 capture accepted: %v",err)}
	bad=append([]NativeRouteKey(nil),keys...)
	bad[3].Prefix=plan.UnderlayRoute.Prefix
	if err=n4NoWFPValidateRouteBatch(bad,id.WintunIndex);!errors.Is(err,ErrNetworkPlan){t.Fatalf("server IPv6 escape accepted: %v",err)}
	ctx:=context.Background()
	backend:=p029NewJournalRouteBackend()
	path:=filepath.Join(t.TempDir(),"state.routes")
	if err=n4NoWFPApplyRoutes(ctx,path,id,keys,backend);err!=nil{t.Fatal(err)}
	if err=n4NoWFPRecoverRoutes(ctx,path,id,keys,backend);err!=nil||backend.removes!=5||len(backend.present)!=0{
		t.Fatalf("IPv6 normal/recovery route cleanup: %v removes=%d",err,backend.removes)
	}
}

func TestIPv6WindowsOriginalPhysicalDNSAPreferenceAndAAAANoFallback(t *testing.T) {
	cfg := faketcp.PhysicalDNSConfig{Source4: netip.MustParseAddr("192.0.2.8"), Resolver4: netip.MustParseAddr("192.0.2.1"), InterfaceIndex: 14}
	const host = "node.example"
	var calls string
	lookup := func(tag, ip string) physicalServerLookup {
		return func(_ context.Context, c faketcp.PhysicalDNSConfig, h string) ([]netip.Addr, error) {
			if c != cfg || h != host {
				t.Fatal("changed DNS endpoint or question")
			}
			calls += tag
			if ip == "" {
				return nil, faketcp.ErrPhysicalDNS
			}
			return []netip.Addr{netip.MustParseAddr(ip)}, nil
		}
	}
	ctx := context.Background()
	ips, err := physicalServerCandidates(ctx, cfg, host, lookup("4", "192.0.2.10"), lookup("6", "fd42::a"))
	if err != nil || calls != "4" || len(ips) != 1 || !ips[0].Is4() {
		t.Fatalf("dual: %v %v calls=%s", ips, err, calls)
	}
	calls = ""
	ips, err = physicalServerCandidates(ctx, cfg, host, lookup("4", ""), lookup("6", "fd42::a"))
	if err != nil || calls != "46" || len(ips) != 1 || ips[0] != netip.MustParseAddr("fd42::a") {
		t.Fatalf("AAAA-only: %v %v calls=%s", ips, err, calls)
	}
	calls = ""
	if _, err = physicalServerCandidates(ctx, cfg, host, lookup("4", ""), lookup("6", "")); !errors.Is(err, ErrServerBootstrapDNS) || calls != "46" {
		t.Fatalf("negative A/AAAA: %v calls=%s", err, calls)
	}
}

func TestH3310DivertIPv6HostEscapeWAL(t *testing.T){
 id:=n4TestConcreteNativeIdentity()
 cfg:=Config{AdapterAlias:"WBD",StatePath:filepath.Join(t.TempDir(),"state.json"),
  Lease4:netip.MustParsePrefix("10.66.0.2/32"),TunnelMTU:1369,
  Physical:PhysicalPath{InterfaceIndex:14},DNSServers4:[]netip.Addr{netip.MustParseAddr("1.1.1.1")}}
 peer,gateway:=netip.MustParseAddr("fd42:3::7"),netip.MustParseAddr("fe80::1")
 plan,err:=BuildNativeDivertNetworkPlan(cfg,peer,gateway)
 if err!=nil{t.Fatal(err)}
 keys,err:=n4NoWFPCompactRouteKeys(plan,id.WintunIndex)
 if err!=nil||len(keys)!=4||keys[0].Prefix!=netip.PrefixFrom(peer,128)||keys[0].Interface!=cfg.Physical.InterfaceIndex||keys[0].NextHop!=gateway{
  t.Fatalf("physical host escape before capture: %v %v",keys,err)
 }
 keys,err=n4NoWFPWithSyntheticTCPKey(keys,plan,netip.MustParseAddr("198.19.42.10"))
 if err!=nil{t.Fatal(err)}
 keys,err=n4NoWFPAppendIPv6Capture(keys,id.WintunIndex)
 if err!=nil||len(keys)!=7{t.Fatalf("route batch: %v %v",keys,err)}
 row,err:=n4NoWFPIPv6RouteRow(keys[0])
 if err!=nil||row.Index!=cfg.Physical.InterfaceIndex||n4IPv6Address(row.NextHop)!=gateway||row.NextHop.Data[5]!=cfg.Physical.InterfaceIndex{t.Fatalf("native scoped host escape: %v %v",row,err)}
 bad:=append([]NativeRouteKey(nil),keys...);bad[0].Interface=id.WintunIndex
 if n4NoWFPValidateRouteBatch(bad,id.WintunIndex)==nil{t.Fatal("host escape accepted on Wintun")}
 bad=append([]NativeRouteKey(nil),keys...);bad[0],bad[1]=bad[1],bad[0]
 if n4NoWFPValidateRouteBatch(bad,id.WintunIndex)==nil{t.Fatal("unordered host escape accepted")}
 backend:=p029NewJournalRouteBackend()
 ctx:=context.Background();path:=cfg.StatePath+".routes"
 if err=n4NoWFPApplyRoutes(ctx,path,id,keys,backend);err!=nil{t.Fatal(err)}
 if err=n4NoWFPRecoverRoutes(ctx,path,id,keys,backend);err!=nil||backend.removes!=len(keys)||len(backend.present)!=0{
  t.Fatalf("exact route WAL cleanup %v removes=%d",err,backend.removes)
 }
}
