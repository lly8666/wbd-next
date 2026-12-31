//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"context"
	"encoding/binary"
	"errors"
	"net"
	"net/netip"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/lly8666/wobuzhidao/internal/faketcp"
	"github.com/lly8666/wobuzhidao/internal/realityfront"
	"golang.org/x/net/dns/dnsmessage"
	"golang.org/x/sys/unix"
)

func TestNativeOuterIPv6OriginalCLIAndExactScope(t *testing.T) {
	cli := func(extra ...string) (config, error) {
		base := []string{"--raw-interface", "underlay0", "--local-port", "41031", "--peer-port", "443",
			"--server-name", "tls.example.test", "--route-key-hex", strings.Repeat("ab", 32),
			"--username", "test", "--password", "test-only", "--tun-ipv4", "10.66.0.2/24",
			"--tunnel-id", "0123456789abcdef0123456789abcdef"}
		return parse("client", append(base, extra...))
	}
	for _, mode := range []string{"normal", "fec-fixed", "fec-auto", "game2", "game4"} {
		cfg, e := cli("--mode", mode, "--local-ip", "fd42:b0d:81::2", "--peer-ip", "fd42:b0d:82::2")
		if e != nil || !configOuterIPv6(cfg) || cfg.outerMTU != 1460 || cfg.serverName != "tls.example.test" || cfg.tunCIDR != "10.66.0.2/24" {
			t.Fatalf("%s: outer/inner family changed: %v", mode, e)
		}
		for i := 0; i < max(1, int(cfg.gameLanes)); i++ {
			f := cfg.originalClientFlow(cfg.localPort + uint16(i))
			if f.Validate() != nil || f.LocalIP6 != cfg.localIP.As16() || f.PeerIP6 != cfg.peerIP.As16() || f.LocalPort != 41031+uint16(i) || f.PeerEndpoint().Addr() != cfg.peerIP {
				t.Fatalf("%s incomplete client tuple: %+v", mode, f)
			}
			server := config{role: "server", localIP: cfg.peerIP, localPort: cfg.peerPort}
			seg := faketcp.Segment{SrcIP6: f.LocalIP6, DstIP6: f.PeerIP6, SrcPort: f.LocalPort, DstPort: f.PeerPort, MSSSet: true, MSS: 1400}
			flow := faketcp.ServerFlowFromSegment(seg)
			if !server.ownsServerEndpoint(flow) || flow.ClientEndpoint().Addr() != cfg.localIP || !validOriginalPeerMSS(seg) {
				t.Fatalf("%s native scope lost", mode)
			}
			flow.ServerIP6[5] ^= 1
			if server.ownsServerEndpoint(flow) {
				t.Fatal("partial IPv6 listener match")
			}
			seg.MSS = 1441
			if validOriginalPeerMSS(seg) {
				t.Fatal("IPv4 MSS ceiling reused on IPv6")
			}
		}
	}
	c, e := cli("--peer-ip", "v6.example.test", "--dns.direct", "fd42:b0d:81::1")
	if e != nil || c.peerIP.IsValid() || c.peerName != "v6.example.test" || c.serverName != "tls.example.test" || !nativeOuterIPv6(c.directDNS) {
		t.Fatalf("transport name vs SNI: %v", e)
	}
	for _, bad := range [][]string{
		{"--local-ip", "192.0.2.1", "--peer-ip", "2001:db8::2"},
		{"--peer-ip", "::ffff:192.0.2.10"}, {"--peer-ip", "::"},
		{"--peer-ip", "[2001:db8::1]"}, {"--peer-ip", "fe80::1%eth0"},
		{"--peer-ip", "v6.example.test"}, {"--peer-ip", "v6.example.test", "--dns.direct", "resolver.test"},
		{"--peer-ip", "2001:db8::1", "--outer-mtu", "1279"},
	} {
		if _, err := cli(bad...); err == nil {
			t.Fatalf("accepted invalid endpoint %v", bad)
		}
	}
}

func TestNativeOuterIPv6ServerSelectionAndManagedStatus(t *testing.T) {
	address := func(s string) net.Addr { return &net.IPNet{IP: net.ParseIP(s), Mask: net.CIDRMask(64, 128)} }
	ip := netip.MustParseAddr("2001:db8:1::1")
	addrs := []net.Addr{address("fe80::1"), address(ip.String()), addrForNATTest("192.0.2.33", 24)}
	if got, e := chooseUnderlayAddress(addrs, netip.IPv6Unspecified()); e != nil || got != ip {
		t.Fatalf("unique v6: %v %v", got, e)
	}
	addrs = append(addrs, address("2001:db8:2::1"))
	if _, e := chooseUnderlayAddress(addrs, netip.IPv6Unspecified()); e == nil {
		t.Fatal("ambiguous v6 accepted")
	}
	if got, e := chooseUnderlayAddress(addrs, ip); e != nil || got != ip {
		t.Fatalf("exact v6: %v %v", got, e)
	}
	if _, e := chooseUnderlayAddress(addrs, netip.MustParseAddr("2001:db8:3::1")); e == nil {
		t.Fatal("foreign v6 accepted")
	}

	cfg := defaultManagedConfig()
	cfg.Listen = net.JoinHostPort(ip.String(), "443")
	cfg.RawInterface = "eth0"
	cfg.OuterMTU = 1500
	cfg.Users = []managedUser{{"test", "test-only"}}
	cfg.RouteKeyFile = t.TempDir() + "/key"
	if err := initServerRouteKeyFile(cfg.RouteKeyFile); err != nil {
		t.Fatal(err)
	}
	args, clean, err := managedArgs(cfg)
	if err != nil {
		t.Fatal(err)
	}
	defer clean()
	server, err := parse("server", args)
	if err != nil || server.localIP != ip || server.localPort != 443 || server.outerMTU != 1500 || !server.mixedModes || server.tunCIDR != "10.66.0.1/15" || server.leasePool.String() != "10.66.128.0/17" || !server.privatePeerTCP {
		t.Fatalf("managed exact IPv6: %v", err)
	}
	if managedRSTTool(ip) != "ip6tables" || managedRSTTool(netip.MustParseAddr("192.0.2.1")) != "iptables" {
		t.Fatal("wrong reset rule address family")
	}
	row := managedClientFor(realityfront.V4LinuxGameCohortID{Lanes: 1}, ip, "10.66.0.128/32", time.Time{})
	row.FEC = "off"
	row.ClientRecordLimit = 1400
	row.ServerRecordLimit = 1400
	row.applyNegotiatedBudget()
	if row.RemoteIP != ip.String() || row.NegotiatedInnerCap == nil || *row.NegotiatedInnerCap != 1369 {
		t.Fatalf("management address or automatic MTU lost: %+v", row)
	}
}

func TestNativeOuterIPv6KernelRouteAndMTU(t *testing.T) {
	peer := netip.MustParseAddr("2001:db8:2::1")
	get := func(name string) (*net.Interface, error) {
		return &net.Interface{Name: name, Index: 14, MTU: 1500}, nil
	}
	json := []byte("[{\"dst\":\"2001:db8:2::1\",\"gateway\":\"fe80::1\",\"dev\":\"eth0\",\"prefsrc\":\"2001:db8:1::2\",\"metrics\":[{\"mtu\":1280}]}]")
	p, e := parseOriginalRouteJSON(json, peer, "wbd0", get)
	if e != nil || !p.valid() || p.mtu != 1280 || p.src.String() != "2001:db8:1::2" || p.gateway.String() != "fe80::1" {
		t.Fatalf("native IPv6 route: %+v %v", p, e)
	}
	for _, bad := range []string{
		strings.Replace(string(json), "1280", "1279", 1),
		strings.Replace(string(json), "2001:db8:1::2", "192.0.2.1", 1),
		strings.Replace(string(json), "eth0", "wbd0", 1),
	} {
		if _, e := parseOriginalRouteJSON([]byte(bad), peer, "wbd0", get); e == nil {
			t.Fatalf("accepted bad route %s", bad)
		}
	}
}

func TestOriginalPhysicalNameSelectionAThenAAAA(t *testing.T) {
	v4 := netip.MustParseAddr("192.0.2.8")
	v6 := netip.MustParseAddr("2001:db8:8::1")
	route := func(peer netip.Addr, tun string) (originalLinuxUnderlay, error) {
		src := netip.MustParseAddr("2001:db8:3::1")
		if peer.Is4() {
			src = netip.MustParseAddr("192.0.2.2")
		}
		return originalLinuxUnderlay{ifindex: 3, iface: "eth0", peer: peer, src: src, mtu: 1500}, nil
	}
	for _, tc := range []struct {
		pin     netip.Addr
		want    netip.Addr
		hasA    bool
		queries string
	}{
		{netip.Addr{}, v4, true, "4"}, {netip.Addr{}, v6, false, "46"}, {v6, v6, true, "6"},
	} {
		var queries string
		lookup := func(_ context.Context, _ config, q dnsmessage.Type) ([]netip.Addr, error) {
			if q == dnsmessage.TypeA {
				queries += "4"
				if tc.hasA {
					return []netip.Addr{v4}, nil
				}
				return nil, nil
			}
			queries += "6"
			return []netip.Addr{v6}, nil
		}
		cfg := config{localIP: tc.pin, peerName: "server.example.test"}
		path, e := originalClientPath(context.Background(), cfg, lookup, route)
		if e != nil || path.peer != tc.want || queries != tc.queries {
			t.Fatalf("selected %v %q err=%v", path.peer, queries, e)
		}
	}
	onlyNumeric, e := originalClientPath(context.Background(), config{peerIP: v6}, nil, route)
	if e != nil || onlyNumeric.peer != v6 {
		t.Fatalf("numeric peer: %v", e)
	}
}

func TestOriginalPeerDNSQuestionAndCNAMEChain(t *testing.T) {
	host := dnsmessage.MustNewName("v6.example.test.")
	alias := dnsmessage.MustNewName("edge.example.test.")
	other := dnsmessage.MustNewName("other.example.test.")
	ip := netip.MustParseAddr("fd42:b0d:82::2")
	q := dnsmessage.Question{Name: host, Class: dnsmessage.ClassINET, Type: dnsmessage.TypeAAAA}
	answer := func(n dnsmessage.Name, addr netip.Addr) dnsmessage.Resource {
		return dnsmessage.Resource{Header: dnsmessage.ResourceHeader{Name: n, Class: dnsmessage.ClassINET}, Body: &dnsmessage.AAAAResource{AAAA: addr.As16()}}
	}
	msg := dnsmessage.Message{Header: dnsmessage.Header{ID: 53, Response: true}, Questions: []dnsmessage.Question{q}, Answers: []dnsmessage.Resource{
		answer(other, netip.MustParseAddr("2001:db8::99")),
		answer(alias, ip), answer(alias, netip.MustParseAddr("::ffff:192.0.2.3")),
		{Header: dnsmessage.ResourceHeader{Name: host, Class: dnsmessage.ClassINET}, Body: &dnsmessage.CNAMEResource{CNAME: alias}},
	}}
	pack := func() []byte {
		wire, e := msg.Pack()
		if e != nil {
			t.Fatal(e)
		}
		return wire
	}
	ips, tc, e := originalPeerAnswers(pack(), 53, q)
	if e != nil || tc || len(ips) != 1 || ips[0] != ip {
		t.Fatalf("wrong AAAA selection %v %v %v", ips, tc, e)
	}
	msg.Truncated = true
	if _, tc, e = originalPeerAnswers(pack(), 53, q); e != nil || !tc {
		t.Fatal("matching TC lost")
	}
	if _, tc, e = originalPeerAnswers(pack(), 55, q); e == nil || tc {
		t.Fatal("foreign ID triggered TCP")
	}
	msg.Questions[0].Name = other
	if _, tc, e = originalPeerAnswers(pack(), 53, q); e == nil || tc {
		t.Fatal("foreign question triggered TCP")
	}
}

func TestNativeOuterIPv6AutoServerBudgets(t *testing.T) {
	defer faketcp.SetPublicV4AdvertisedMSS(1420) // ordinary 1460-byte outer IPv4
	defer faketcp.SetPublicIPv6AdvertisedMSS(1400)
	c := config{role: "server", serverAuto: true, outerMTU: 1460, localPort: 443, fecMode: realityfront.FecV2Off}
	if _, err := prepareOriginalOuterMTU(&c, 1500); err != nil {
		t.Fatal(err)
	}
	if c.innerMTU != 1369 || c.recordLimit != 0 || c.localIP.IsValid() {
		t.Fatalf("shared TUN or unscoped record offer: %+v", c)
	}
	for _, tc := range []struct {
		address string
		mss     uint16
		inner   int
	}{{"192.0.2.2", 1420, 1389}, {"2001:db8::2", 1400, 1369}} {
		addr := netip.MustParseAddr(tc.address)
		ep, ok := c.outerEndpointForAddress(addr)
		scoped := c.withServerEndpoint(ep)
		if !ok || ep.addr != addr || ep.mss != tc.mss || ep.recordLimit != tc.mss ||
			ep.innerMTU != tc.inner || scoped.localIP != addr || scoped.recordLimit != tc.mss || scoped.innerMTU != c.innerMTU {
			t.Fatalf("wrong budget for %s: %+v", addr, ep)
		}
	}
	c.outerMTU = 1279
	if _, err := prepareOriginalOuterMTU(&c, 1500); err != nil {
		t.Fatalf("IPv6 rejected the independently viable IPv4: %v", err)
	}
	if _, ok := c.outerEndpointForAddress(netip.MustParseAddr("2001:db8::2")); ok {
		t.Fatal("IPv6 accepted below its MTU minimum")
	}
	if _, ok := c.outerEndpointForAddress(netip.MustParseAddr("192.0.2.2")); !ok {
		t.Fatal("IPv4 lost its independent MTU budget")
	}
}

func TestNativeOuterIPv6AutoServerRtnetlinkAddressFlags(t *testing.T) {
	const ifindex = 11
	for _, tc := range []struct {
		addr, local     string
		flags           uint32
		index           uint32
		want, preferred bool
	}{
		{"2001:db8::2", "", 0, ifindex, true, true},
		{"2001:db8::2", "", unix.IFA_F_DEPRECATED, ifindex, true, false},
		{"2001:db8::2", "", unix.IFA_F_TENTATIVE, ifindex, false, false},
		{"2001:db8::2", "", unix.IFA_F_DADFAILED, ifindex, false, false},
		{"2001:db8::2", "", unix.IFA_F_TEMPORARY, ifindex, false, false},
		{"fe80::2", "", 0, ifindex, false, false},
		{"2001:db8::2", "", 0, ifindex + 1, false, false},
		{"192.0.2.44", "192.0.2.2", unix.IFA_F_SECONDARY, ifindex, true, true},
	} {
		addr := netip.MustParseAddr(tc.addr)
		data := make([]byte, syscall.SizeofIfAddrmsg)
		data[0] = unix.AF_INET6
		if addr.Is4() {
			data[0] = unix.AF_INET
		}
		binary.NativeEndian.PutUint32(data[4:8], tc.index)
		addAttr := func(kind uint16, value []byte) {
			a := make([]byte, syscall.SizeofRtAttr+len(value))
			binary.NativeEndian.PutUint16(a[0:2], uint16(len(a)))
			binary.NativeEndian.PutUint16(a[2:4], kind)
			copy(a[4:], value)
			data = append(data, a...)
		}
		var flags [4]byte
		binary.NativeEndian.PutUint32(flags[:], tc.flags)
		addAttr(unix.IFA_FLAGS, flags[:])
		addAttr(unix.IFA_ADDRESS, addr.AsSlice())
		if tc.local != "" {
			addr = netip.MustParseAddr(tc.local)
			addAttr(unix.IFA_LOCAL, addr.AsSlice())
		}
		msg := syscall.NetlinkMessage{Header: syscall.NlMsghdr{Type: unix.RTM_NEWADDR, Len: uint32(syscall.NLMSG_HDRLEN + len(data))}, Data: data}
		got, ok, err := parseOriginalServerAddress(&msg, ifindex)
		if err != nil || ok != tc.want || ok && (got.addr != addr || got.preferred != tc.preferred) {
			t.Fatalf("netlink %s flags=%x iface=%d -> %+v (%t %v)", tc.addr, tc.flags, tc.index, got, ok, err)
		}
	}
}

func TestNativeOuterHandoffSeparatesRetiredAddressFromBadTuple(t *testing.T) {
	v4 := netip.MustParseAddr("192.0.2.2")
	v6 := netip.MustParseAddr("2001:db8::2")
	cfg := config{serverAuto: true, localPort: 443, serverEndpoints: []originalServerEndpoint{
		{addr: netip.IPv4Unspecified()}, {addr: netip.IPv6Unspecified()},
	}}
	flows := []faketcp.ServerFlow{{ServerIP: v4.As4(), ServerPort: 443}, {ServerIP6: v6.As16(), ServerPort: 443}}
	mux := &originalServerColdMux{scopes: map[netip.Addr]*originalServerColdScope{
		v4: {addr: v4, accepting: true, detached: 1},
		v6: {addr: v6, accepting: true},
	}}
	for i, addr := range []netip.Addr{v4, v6} {
		flow := flows[i]
		if !originalServerFlowConfigured(cfg, flow) || !originalServerFlowOwned(cfg, mux, flow) {
			t.Fatalf("live configured endpoint rejected: %s", addr)
		}
		wrongPort := flow
		wrongPort.ServerPort++
		if originalServerFlowConfigured(cfg, wrongPort) {
			t.Fatalf("wrong service port accepted: %s", addr)
		}
		explicit := cfg
		explicit.serverAuto = false
		explicit.localIP = addr
		if !originalServerFlowConfigured(explicit, flow) || originalServerFlowConfigured(explicit, flows[1-i]) {
			t.Fatalf("explicit CLI endpoint was broadened: %s", addr)
		}
	}

	// The TLS result still carries its valid exact tuple when the
	// address watcher retires the socket just before filter handoff.
	delete(mux.scopes, v6)
	if !originalServerFlowConfigured(cfg, flows[1]) || originalServerFlowOwned(cfg, mux, flows[1]) {
		t.Fatal("removed exact tuple lost its config identity or remained live")
	}
	if err := updateOriginalServerDetached(mux, nil, flows[1]); !errors.Is(err, errOriginalColdAddressGone) {
		t.Fatalf("handoff did not report scoped retirement: %v", err)
	}
	if !mux.isCurrent(v4) || mux.scopes[v4].detached != 1 {
		t.Fatal("retired address changed the live sibling filter")
	}
}

func TestNativeOuterMuxSIGTERMDoesNotPublishClosedReader(t *testing.T) {
	parent, stop := context.WithCancel(context.Background())
	defer stop()
	muxCtx, closeMux := context.WithCancel(parent)
	mux := &originalServerColdMux{ctx: muxCtx}
	// Simulate the mux waking before its admission-loop sibling sees Stop.
	closeMux()
	_, _, err := mux.ReadSegment()
	if err != net.ErrClosed || originalServerColdReadCanceled(parent, mux, err) {
		t.Fatalf("unrequested close classified as orderly Stop: %v", err)
	}
	stop()
	if !originalServerColdReadCanceled(parent, mux, err) {
		t.Fatal("owned reader wake on signal was classified as a transport error")
	}
	for _, unexpected := range []error{syscall.EIO, errors.Join(err, syscall.EIO)} {
		if originalServerColdReadCanceled(parent, mux, unexpected) {
			t.Fatalf("real transport error masked during Stop: %v", unexpected)
		}
	}
	if originalServerColdReadCanceled(parent, nil, err) {
		t.Fatal("non-mux endpoint was classified as an owned mux wake")
	}
}

type h3357DNSTimeout struct{}
func(h3357DNSTimeout)Error()string{return "test timeout"}
func(h3357DNSTimeout)Timeout()bool{return true}
func(h3357DNSTimeout)Temporary()bool{return true}
func TestH3357PhysicalDNSRetryAndValidNegative(t *testing.T){
 waits:=[]time.Duration{time.Second,time.Second,time.Second,time.Second}
 sent,received:=0,0
 ip:=netip.MustParseAddr("192.0.2.8")
 ips,tc,e:=originalPeerUDPExchange(context.Background(),waits,func()error{sent++;return nil},
  func(time.Time)([]byte,error){received++;if received<3{return nil,h3357DNSTimeout{}};return []byte{1},nil},
  func([]byte)([]netip.Addr,bool,error){return []netip.Addr{ip},false,nil})
 if e!=nil||tc||len(ips)!=1||ips[0]!=ip||sent!=3{t.Fatalf("retry %v %t %v sends=%d",ips,tc,e,sent)}
 sent=0
 _,tc,e=originalPeerUDPExchange(context.Background(),waits,func()error{sent++;return nil},
  func(time.Time)([]byte,error){return []byte{1},nil},
  func([]byte)([]netip.Addr,bool,error){return nil,true,nil})
 if e!=nil||!tc||sent!=1{t.Fatal("TC not immediate")}
 sent=0
 _,tc,e=originalPeerUDPExchange(context.Background(),waits,func()error{sent++;return nil},
  func(time.Time)([]byte,error){return []byte{1},nil},
  func([]byte)([]netip.Addr,bool,error){return nil,false,originalPeerDNSCodeError{code:dnsmessage.RCodeNameError}})
 if e==nil||tc||sent!=1{t.Fatal("NXDOMAIN triggered more UDP/TCP")}
 sent=0
 _,tc,e=originalPeerUDPExchange(context.Background(),waits,func()error{sent++;return nil},
  func(time.Time)([]byte,error){return nil,h3357DNSTimeout{}},
  func([]byte)([]netip.Addr,bool,error){t.Fatal("unexpected packet");return nil,false,nil})
 if !errors.Is(e,errOriginalPeerUDPTimeout)||tc||sent!=4{t.Fatalf("timeout %v %d",e,sent)}
 ctx,cancel:=context.WithCancel(context.Background());sent=0
 _,_,e=originalPeerUDPExchange(ctx,waits,func()error{sent++;return nil},
  func(time.Time)([]byte,error){cancel();return nil,h3357DNSTimeout{}},
  func([]byte)([]netip.Addr,bool,error){t.Fatal("parse after cancel");return nil,false,nil})
 if !errors.Is(e,context.Canceled)||sent!=1{t.Fatalf("cancel %v %d",e,sent)}
}
func TestH3357PreTunDNSFailureRetriesWithoutOwnerAndStops(t *testing.T){
 ip:=netip.MustParseAddr("192.0.2.8")
 route:=func(peer netip.Addr,_ string)(originalLinuxUnderlay,error){
  return originalLinuxUnderlay{ifindex:3,iface:"eth0",peer:peer,src:netip.MustParseAddr("192.0.2.2"),mtu:1500},nil
 }
 calls:=0;var delays []time.Duration
 lookup:=func(context.Context,config,dnsmessage.Type)([]netip.Addr,error){
  calls++;if calls<=2{return nil,errors.New("temporary DNS timeout")};return []netip.Addr{ip},nil
 }
 path,e:=initialOriginalClientPathWithWait(context.Background(),config{peerName:"vpn.example.test"},lookup,route,
  func(_ context.Context,d time.Duration)error{delays=append(delays,d);return nil})
 if e!=nil||path.peer!=ip||calls!=3||len(delays)!=1||delays[0]!=time.Second{t.Fatalf("cold retry %v %v calls=%d waits=%v",path,e,calls,delays)}
 ctx,cancel:=context.WithCancel(context.Background())
 _,e=initialOriginalClientPathWithWait(ctx,config{peerName:"vpn.example.test"},func(context.Context,config,dnsmessage.Type)([]netip.Addr,error){return nil,errors.New("timeout")},route,
  func(ctx context.Context,d time.Duration)error{cancel();return ctx.Err()})
 if !errors.Is(e,context.Canceled){t.Fatalf("Stop before TUN %v",e)}
 numericCalls:=0
 _,e=initialOriginalClientPathWithWait(context.Background(),config{peerIP:ip,reconnectMaxAttempts:1},nil,
  func(netip.Addr,string)(originalLinuxUnderlay,error){numericCalls++;return originalLinuxUnderlay{},errors.New("no route")},
  func(_ context.Context,d time.Duration)error{if d!=time.Second{t.Fatalf("numeric delay %v",d)};return nil})
 if !errors.Is(e,errOriginalReconnectExhausted)||numericCalls!=2{t.Fatalf("numeric retry budget calls=%d error=%v",numericCalls,e)}
}

func TestH3359InitialPathBudgetTransfersUntilReady(t *testing.T){
 ip:=netip.MustParseAddr("192.0.2.8")
 c:=config{peerIP:ip,reconnectMaxAttempts:2,reconnectAttemptsUsed:1}
 c.reconnectBudget=originalReconnectBudget(c)
 calls:=0
 path,e:=initialOriginalClientPathWithWait(context.Background(),c,nil,
  func(peer netip.Addr,_ string)(originalLinuxUnderlay,error){
   calls++;if calls==1{return originalLinuxUnderlay{},errors.New("temporary route loss")}
   return originalLinuxUnderlay{ifindex:3,iface:"eth0",peer:peer,src:netip.MustParseAddr("192.0.2.2"),mtu:1500},nil
  },
  func(_ context.Context,d time.Duration)error{if d!=2*time.Second{t.Fatalf("resumed delay %v",d)};return nil})
 if e!=nil||!path.valid()||calls!=2||c.reconnectBudget.Attempt()!=2{t.Fatalf("bootstrap budget %v %v calls=%d",path,e,calls)}
 if _,e=originalReserveReconnect(c,c.reconnectBudget,errors.New("TLS timed out"));!errors.Is(e,errOriginalReconnectExhausted){t.Fatalf("path READY incorrectly reset budget: %v",e)}
 c.reconnectBudget.Reset()
 if d,e:=originalReserveReconnect(c,c.reconnectBudget,errors.New("native stopped"));e!=nil||d!=time.Second{t.Fatalf("actual READY reset %v %v",d,e)}
 for i,want:=range []time.Duration{time.Second,2*time.Second,4*time.Second,8*time.Second,16*time.Second,30*time.Second,30*time.Second}{
  if d:=originalPathRetry(i+1);d!=want{t.Fatalf("watch backoff attempt=%d actual=%v expected=%v",i+1,d,want)}
 }
}

func TestH3359PendingWatcherTimerUpgradedForDeadOwner(t *testing.T){
 for _,tc:=range []struct{ownerFree,charged,want bool}{
  {true,false,true}, // candidate failed while watcher retry pending
  {true,true,false}, // existing real reservation is already counted
  {false,false,false}, // healthy/watch only
  {false,true,false}, // retain an already reserved retry without double-counting
 }{
  if got:=originalRetryNeedsUpgrade(tc.ownerFree,tc.charged);got!=tc.want{
   t.Fatalf("ownerFree=%t charged=%t upgrade=%t want=%t",tc.ownerFree,tc.charged,got,tc.want)
  }
 }
}
