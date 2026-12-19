package dnsnative

import (
	"bytes"
	"context"
	"encoding/binary"
	"errors"
	"fmt"
	"net"
	"net/netip"
	"strings"
	"sync"
	"testing"
	"time"
)

type call struct {
	path        Path
	proto, addr string
}

func mockUpstream(t *testing.T, reply func(string, []byte) []byte) netip.AddrPort {
	t.Helper()
	tcp, e := net.ListenTCP("tcp4", &net.TCPAddr{IP: net.IPv4(127, 0, 0, 1)})
	if e != nil {
		t.Fatal(e)
	}
	addr := tcp.Addr().(*net.TCPAddr).AddrPort()
	udp, e := net.ListenUDP("udp4", net.UDPAddrFromAddrPort(addr))
	if e != nil {
		tcp.Close()
		t.Fatal(e)
	}
	var wg sync.WaitGroup
	wg.Add(2)
	go func() {
		defer wg.Done()
		for {
			c, e := tcp.AcceptTCP()
			if e != nil {
				return
			}
			_ = c.SetDeadline(time.Now().Add(time.Second))
			if p, e := readFrame(c, MaxQuery); e == nil {
				if a := reply("tcp", p); a != nil {
					_ = writeFrame(c, a)
				}
			}
			_ = c.Close()
		}
	}()
	go func() {
		defer wg.Done()
		var p [MaxQuery + 1]byte
		for {
			n, peer, e := udp.ReadFromUDPAddrPort(p[:])
			if e != nil {
				return
			}
			if a := reply("udp", p[:n]); a != nil {
				_, _ = udp.WriteToUDPAddrPort(a, peer)
			}
		}
	}()
	t.Cleanup(func() { _ = tcp.Close(); _ = udp.Close(); wg.Wait() })
	return addr
}

func questionWire(name string, id byte) []byte {
	p := make([]byte, 12)
	p[1], p[2], p[5] = id, 1, 1
	for _, label := range strings.Split(name, ".") {
		p = append(p, byte(len(label)))
		p = append(p, label...)
	}
	return append(p, 0, 0, 1, 0, 1)
}

func answerWire(p []byte, tag byte) []byte {
	q, e := parseQuery(p)
	if e != nil {
		return nil
	}
	a := questionReply(p, q, 0x8180)
	a[7] = 1
	return append(a, 0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, 192, 0, 2, tag)
}

func queryRelay(t *testing.T, r *Relay, proto string, p []byte) []byte {
	t.Helper()
	c, e := net.DialTimeout(proto, r.Addr().String(), time.Second)
	if e != nil {
		t.Fatal(e)
	}
	defer c.Close()
	_ = c.SetDeadline(time.Now().Add(time.Second))
	if proto == "tcp" {
		if e = writeFrame(c, p); e != nil {
			t.Fatal(e)
		}
		a, e := readFrame(c, MaxReply)
		if e != nil {
			t.Fatal(e)
		}
		return a
	}
	if n, e := c.Write(p); n != len(p) || e != nil {
		t.Fatalf("UDP send %d: %v", n, e)
	}
	b := make([]byte, MaxReply)
	n, e := c.Read(b)
	if e != nil {
		t.Fatal(e)
	}
	return b[:n]
}

func dialObserved(ch chan<- call) DialFunc {
	return func(ctx context.Context, path Path, proto, addr string) (net.Conn, error) {
		if ch != nil {
			select {
			case ch <- call{path, proto, addr}:
			default:
				return nil, errors.New("unexpected duplicate DNS dial")
			}
		}
		var d net.Dialer
		return d.DialContext(ctx, proto, addr)
	}
}

func expectCall(t *testing.T, ch <-chan call, want call) {
	t.Helper()
	select {
	case c := <-ch:
		if c != want {
			t.Fatalf("upstream scope mismatch: got %+v, want %+v", c, want)
		}
	case <-time.After(time.Second):
		t.Fatalf("no upstream call: %+v", want)
	}
}
func makeRelay(t *testing.T, cfg Config) *Relay {
	t.Helper()
	r, e := New(cfg)
	if e != nil {
		t.Fatal(e)
	}
	relay, e := Start(context.Background(), 123, r)
	if e != nil {
		t.Fatal(e)
	}
	t.Cleanup(func() {
		if e := relay.Close(); e != nil {
			t.Error(e)
		}
	})
	if relay.Generation() != 123 || relay.Port() == 0 || relay.Addr().Addr().String() != "127.0.0.1" {
		t.Fatal("listener escaped its owner or private bind")
	}
	return relay
}

func TestDNSPoliciesWithRealLoopbackUDPAndTCP(t *testing.T) {
	physical := mockUpstream(t, func(_ string, p []byte) []byte { return answerWire(p, 12) })
	tunnel := mockUpstream(t, func(_ string, p []byte) []byte { return answerWire(p, 24) })
	rules, e := LoadCN([]byte("example.cn\n=match.only\nkeyword:known-tag\nregexp:^node[0-9]+\\.test$\n"))
	if e != nil {
		t.Fatal(e)
	}
	for _, s := range []string{"EXAMPLE.CN.", "foo.example.cn", "match.only", "has.known-tag.test", "node42.test"} {
		if !rules.Match(s) {
			t.Errorf("missing CN match %s", s)
		}
	}
	for _, s := range []string{"outside.example", "notexample.cn", "x.match.only", "example.cn.attacker.test"} {
		if rules.Match(s) {
			t.Errorf("wrong CN match %s", s)
		}
	}
	for _, tt := range []struct {
		name   string
		policy Policy
		paths  [2]Path
	}{
		{"tunnel", PolicyTunnel, [2]Path{Tunnel, Tunnel}},
		{"physical", PolicyPhysical, [2]Path{Physical, Physical}},
		{"CN", PolicyCNSplit, [2]Path{Physical, Tunnel}},
	} {
		t.Run(tt.name, func(t *testing.T) {
			calls := make(chan call, 8)
			relay := makeRelay(t, Config{Policy: tt.policy, Physical: physical, Tunnel: tunnel, Match: rules.Match, Dial: dialObserved(calls)})
			for _, proto := range []string{"udp", "tcp"} {
				for i, name := range []string{"WWW.Example.CN", "notexample.cn"} {
					ep, tag := tunnel, byte(24)
					if tt.paths[i] == Physical {
						ep, tag = physical, 12
					}
					p := questionWire(name, byte(i+1))
					if a := queryRelay(t, relay, proto, p); !bytes.Equal(a, answerWire(p, tag)) {
						t.Fatal("actual origin answer not preserved")
					}
					expectCall(t, calls, call{tt.paths[i], proto, ep.String()})
					p[1] = 7
					if a := queryRelay(t, relay, proto, p); !bytes.Equal(a, answerWire(p, tag)) || len(calls) != 0 {
						t.Fatal("cache failed ID rewrite or unexpectedly dialed")
					}
				}
			}
		})
	}
}

func TestTCOnlyRetriesSamePathAndLocalUDPLimits(t *testing.T) {
	p := mockUpstream(t, func(proto string, p []byte) []byte {
		q, _ := parseQuery(p)
		if proto == "udp" {
			return questionReply(p, q, 0x8380)
		}
		a := questionReply(p, q, 0x8180)
		a[7] = 3
		for i := 0; i < 3; i++ {
			a = append(a, 0xc0, 0x0c, 0, 16, 0, 1, 0, 0, 0, 60, 0, 181, 180)
			a = append(a, bytes.Repeat([]byte{'x'}, 180)...)
		}
		return a
	})
	calls := make(chan call, 8)
	relay := makeRelay(t, Config{Policy: PolicyPhysical, Physical: p, Dial: dialObserved(calls)})
	q := questionWire("big.example", 1)
	parsed, _ := parseQuery(q)
	if a := queryRelay(t, relay, "udp", q); !bytes.Equal(a, questionReply(q, parsed, 0x8380)) {
		t.Fatal("legacy 512B UDP needs valid question-only TC")
	}
	edns := append([]byte(nil), q...)
	edns[11] = 1
	edns = append(edns, 0, 0, 41, 4, 208, 0, 0, 0, 0, 0, 0) // EDNS maximum 1232
	for _, r := range []struct {
		proto string
		p     []byte
	}{{"udp", edns}, {"tcp", q}} {
		if a := queryRelay(t, relay, r.proto, r.p); len(a) <= 512 || len(a) > 1232 || a[2]&2 != 0 {
			t.Fatalf("%s didn't return complete answer: %d", r.proto, len(a))
		}
	}
	for _, proto := range []string{"udp", "tcp", "udp", "tcp", "tcp"} {
		expectCall(t, calls, call{Physical, proto, p.String()})
	}
}

func TestRejectedIDWithTCNeverFallsBack(t *testing.T) {
	p := mockUpstream(t, func(_ string, p []byte) []byte {
		q, _ := parseQuery(p)
		a := questionReply(p, q, 0x8380)
		a[1] ^= 1
		return a
	})
	alternate := mockUpstream(t, func(_ string, p []byte) []byte { return answerWire(p, 99) })
	calls := make(chan call, 8)
	relay := makeRelay(t, Config{Policy: PolicyCNSplit, Physical: p, Tunnel: alternate,
		Match: func(string) bool { return true }, Dial: dialObserved(calls)})
	for _, proto := range []string{"udp", "tcp"} {
		a := queryRelay(t, relay, proto, questionWire("test.example", 7))
		if binary.BigEndian.Uint16(a[2:4])&0xf != 2 {
			t.Fatal("mismatched reply did not produce SERVFAIL")
		}
		expectCall(t, calls, call{Physical, proto, p.String()})
		if len(calls) != 0 {
			t.Fatal("bad reply opened fallback")
		}
	}
}

func TestOwnerStopCancelsStalledQueryAndTCPClient(t *testing.T) {
	seen := make(chan struct{}, 4)
	ep := mockUpstream(t, func(_ string, p []byte) []byte { seen <- struct{}{}; return nil })
	res, e := New(Config{Policy: PolicyTunnel, Tunnel: ep, Dial: dialObserved(nil)})
	if e != nil {
		t.Fatal(e)
	}
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	relay, e := Start(ctx, 41, res)
	if e != nil {
		t.Fatal(e)
	}
	defer relay.Close()
	port := relay.Port()
	tcp, e := net.Dial("tcp4", relay.Addr().String())
	if e != nil {
		t.Fatal(e)
	}
	defer tcp.Close()
	if _, e = tcp.Write([]byte{0}); e != nil {
		t.Fatal(e)
	} // partial TCP frame
	udp, e := net.Dial("udp4", relay.Addr().String())
	if e != nil {
		t.Fatal(e)
	}
	defer udp.Close()
	if _, e = udp.Write(questionWire("stall.example", 3)); e != nil {
		t.Fatal(e)
	}
	select {
	case <-seen:
	case <-time.After(time.Second):
		t.Fatal("upstream did not receive")
	}
	cancel()
	select {
	case <-relay.Done():
	case <-time.After(time.Second):
		t.Fatal("Stop waited for blocked query or accepted TCP")
	}
	if e = relay.Close(); e != nil {
		t.Fatal(e)
	}
	_ = tcp.SetReadDeadline(time.Now().Add(time.Second))
	_, e = tcp.Read(make([]byte, 1))
	if e == nil {
		t.Fatal("old TCP connection still readable")
	}
	if ne, ok := e.(net.Error); ok && ne.Timeout() {
		t.Fatal("old accepted TCP kept open")
	}
	next, e := Start(context.Background(), 42, res, port)
	if e != nil {
		t.Fatal(e)
	}
	defer next.Close()
	if next.Port() != port || next.Generation() != 42 {
		t.Fatal("new generation failed exact TCP/UDP port rebind")
	}
}

func TestRealUpstreamEDNSAdmissionsRemainBounded(t *testing.T) {
	seen := make(chan struct{}, maxFlight+1)
	ep := mockUpstream(t, func(_ string, p []byte) []byte { seen <- struct{}{}; return nil })
	res, e := New(Config{Policy: PolicyTunnel, Tunnel: ep, Dial: dialObserved(nil)})
	if e != nil {
		t.Fatal(e)
	}
	ctx, cancel := context.WithCancel(context.Background())
	var wg sync.WaitGroup
	defer func() { cancel(); wg.Wait() }()
	for i := 0; i < maxFlight; i++ {
		wg.Add(1)
		go func(i int) {
			defer wg.Done()
			p := questionWire("same.example", byte(i))
			p[11] = 1
			p = append(p, 0, 0, 41, 4, 208, 0, 0, 0, 0, 0, 0)
			if _, err := res.Resolve(ctx, p); err == nil {
				t.Error("stalled upstream unexpectedly answered")
			}
		}(i)
	}
	tm := time.NewTimer(2 * time.Second)
	defer tm.Stop()
	for i := 0; i < maxFlight; i++ {
		select {
		case <-seen:
		case <-tm.C:
			t.Fatal("expected real loopback admission")
		}
	}
	if _, e = res.Resolve(ctx, questionWire("excess.example", 90)); !errors.Is(e, ErrBusy) {
		t.Fatalf("uncached EDNS requests evaded limit: %v", e)
	}
}
func TestCNRuleAndPolicyBounds(t *testing.T) {
	if _, e := LoadCN([]byte("regexp:(a{1000}){1000}\n")); e == nil {
		t.Fatal("unbounded repeat accepted")
	}
	var many strings.Builder
	for i := 0; i < 100; i++ {
		fmt.Fprintf(&many, "regexp:^q%d\\.test$\n", i)
	}
	if _, e := LoadCN([]byte(many.String())); e == nil {
		t.Fatal("too many regex rules accepted")
	}
	if _, e := LoadPinnedCN([]byte(strings.Repeat("domain:fake.test\n", 1000))); e == nil {
		t.Fatal("wrong corpus accepted as pinned")
	}
	if _, e := New(Config{Policy: PolicyPhysical, Physical: netip.MustParseAddrPort("0.0.0.0:53"), Dial: dialObserved(nil)}); !errors.Is(e, ErrInvalid) {
		t.Fatalf("unspecified upstream accepted: %v", e)
	}
	if _, e := New(Config{Policy: PolicyCNSplit, Dial: dialObserved(nil)}); !errors.Is(e, ErrUnbound) {
		t.Fatalf("split without matcher accepted: %v", e)
	}
}

func TestTunnelEDNSClampedBeforeUDP(t *testing.T) {
	type wrote struct {
		proto  string
		packet []byte
	}
	onWire := make(chan wrote, 3)
	ep := mockUpstream(t, func(proto string, raw []byte) []byte {
		q, _ := parseQuery(raw)
		onWire <- wrote{proto, append([]byte(nil), raw...)}
		if proto == "udp" && binary.BigEndian.Uint16(raw[q.end+3:q.end+5]) > 1232 {
			return nil // model silent loss of a reply above the path budget
		}
		return answerWire(raw, 9)
	})
	r, e := New(Config{Policy: PolicyTunnel, Tunnel: ep, Dial: dialObserved(nil)})
	if e != nil {
		t.Fatal(e)
	}
	p := questionWire("large.example", 9)
	p[11] = 1
	p = append(p, 0, 0, 41, 16, 0, 0, 0, 128, 0, 0, 4, 0, 12, 0, 0) // 4096, DO, empty padding option
	orig := append([]byte(nil), p...)
	q, _ := parseQuery(p)
	ctx, cancel := context.WithTimeout(context.Background(), 700*time.Millisecond)
	defer cancel()
	if a, err := r.Resolve(ctx, p); err != nil || !bytes.Equal(a, answerWire(p, 9)) {
		t.Fatalf("tunnel EDNS clamp failed: %v", err)
	}
	w := <-onWire
	if w.proto != "udp" || binary.BigEndian.Uint16(w.packet[q.end+3:q.end+5]) != 1232 ||
		!bytes.Equal(w.packet[q.end+5:], orig[q.end+5:]) || !bytes.Equal(p, orig) || len(onWire) != 0 {
		t.Fatal("clamp changed caller bytes, options, or protocol")
	}
}

func TestUDPSilenceRetriesSameUpstreamTCP(t *testing.T) {
	up := mockUpstream(t, func(proto string, raw []byte) []byte {
		if proto == "udp" {
			return nil
		}
		// Return an ordinary AAAA RR verbatim (including the original question).
		q, _ := parseQuery(raw)
		a := questionReply(raw, q, 0x8180)
		a[7] = 1
		return append(a, 0xc0, 0x0c, 0, 28, 0, 1, 0, 0, 0, 60, 0, 16,
			0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1)
	})
	calls := make(chan call, 4)
	r, e := New(Config{Policy: PolicyTunnel, Tunnel: up, Dial: dialObserved(calls)})
	if e != nil {
		t.Fatal(e)
	}
	p := questionWire("aaaa.example", 27)
	p[len(p)-3] = 28
	ctx, cancel := context.WithTimeout(context.Background(), 750*time.Millisecond)
	defer cancel()
	a, e := r.Resolve(ctx, p)
	expectCall(t, calls, call{Tunnel, "udp", up.String()})
	if e != nil || len(a) == 0 || a[len(a)-1] != 1 {
		t.Fatalf("same upstream TCP failed after UDP silence: %v", e)
	}
	expectCall(t, calls, call{Tunnel, "tcp", up.String()})
	if len(calls) != 0 {
		t.Fatal("extraneous upstream calls")
	}
}

func TestTunnelBudgetAndDNSRcodes(t *testing.T) {
	for _, tt := range []struct {
		name   string
		policy Policy
		budget int
		flags  uint16
		proto  string
		offer  uint16
	}{
		{"measured_cap", PolicyTunnel, 1080, 0x8183, "udp", 1080}, // NXDOMAIN
		{"min_udp_impossible", PolicyTunnel, 400, 0x8180, "tcp", 4096},
		{"valid_servfail", PolicyTunnel, 1080, 0x8182, "udp", 1080},
		{"no_edns_growth", PolicyTunnel, 1080, 0x8180, "udp", 900},
		{"physical_unchanged", PolicyPhysical, 1080, 0x8180, "udp", 4096},
	} {
		t.Run(tt.name, func(t *testing.T) {
			type seen struct {
				proto string
				offer uint16
			}
			onWire := make(chan seen, 4)
			ep := mockUpstream(t, func(proto string, p []byte) []byte {
				q, e := parseQuery(p)
				if e != nil {
					return nil
				}
				onWire <- seen{proto, binary.BigEndian.Uint16(p[q.end+3 : q.end+5])}
				return questionReply(p, q, tt.flags)
			})
			r, e := New(Config{Policy: tt.policy, Physical: ep, Tunnel: ep, TunnelUDPMax: tt.budget, Dial: dialObserved(nil)})
			if e != nil {
				t.Fatal(e)
			}
			p := questionWire("result.example", 12)
			p[11] = 1
			p = append(p, 0, 0, 41, 16, 0, 0, 0, 0, 0, 0, 0)
			q, _ := parseQuery(p)
			if tt.name == "no_edns_growth" {
				binary.BigEndian.PutUint16(p[q.end+3:q.end+5], 900)
			}
			ctx, cancel := context.WithTimeout(context.Background(), 700*time.Millisecond)
			defer cancel()
			a, e := r.Resolve(ctx, p)
			if e != nil || !bytes.Equal(a, questionReply(p, q, tt.flags)) {
				t.Fatalf("RCODE/answer changed: %v", e)
			}
			if got := <-onWire; got != (seen{tt.proto, tt.offer}) || len(onWire) != 0 {
				t.Fatalf("wire path/EDNS got %+v", got)
			}
		})
	}
}

func TestIPv4OnlyManagedDNSOnUDPAndTCP(t *testing.T) {
	physical := mockUpstream(t, func(_ string, p []byte) []byte { return answerWire(p, 11) })
	tunnel := mockUpstream(t, func(_ string, p []byte) []byte { return answerWire(p, 22) })
	for _, tt := range []struct {
		name     string
		policy   Policy
		ipv4Only bool
	}{
		{"Tunnel", PolicyTunnel, true},
		{"Direct", PolicyPhysical, true},
		{"Split", PolicyCNSplit, true},
		{"NotManaged", PolicyTunnel, false},
	} {
		t.Run(tt.name, func(t *testing.T) {
			calls := make(chan call, 8)
			r := makeRelay(t, Config{
				Policy: tt.policy, Physical: physical, Tunnel: tunnel, Dial: dialObserved(calls),
				Match: func(name string) bool { return name == "direct.test" }, IPv4Only: tt.ipv4Only,
			})
			for _, proto := range []string{"udp", "tcp"} {
				for i, name := range []string{"Direct.Test", "Tunnel.Test"} {
					p := questionWire(name, byte(i+17))
					a := queryRelay(t, r, proto, p)
					path, ep, tag := Tunnel, tunnel, byte(22)
					if tt.policy == PolicyPhysical || (tt.policy == PolicyCNSplit && i == 0) {
						path, ep, tag = Physical, physical, 11
					}
					expectCall(t, calls, call{path, proto, ep.String()})
					if !bytes.Equal(a, answerWire(p, tag)) {
						t.Fatalf("%s %s: A not returned from selected path: %x", proto, name, a)
					}

					p[0], p[3], p[len(p)-3] = 0xb3, 0x30, 28 // CD + incoming AD must not result in outgoing AD
					q, err := parseQuery(p)
					if err != nil {
						t.Fatal(err)
					}
					for _, edns := range []bool{false, true} {
						w := append([]byte(nil), p...)
						if edns {
							w[11] = 1
							w = append(w, 0, 0, 41, 4, 208, 0, 0, 0x80, 0, 0, 4, 0, 12, 0, 0)
						}
						got := queryRelay(t, r, proto, w)
						if !tt.ipv4Only {
							expectCall(t, calls, call{path, proto, ep.String()})
							if !bytes.Equal(got, answerWire(w, tag)) {
								t.Fatalf("flag not enabled: response changed: %x", got)
							}
							continue
						}
						want := questionReply(p, q, 0x8190)
						if edns {
							want[11] = 1
							want = append(want, 0, 0, 41, byte(MaxQuery>>8), byte(MaxQuery&255), 0, 0, 0x80, 0, 0, 0)
						}
						if !bytes.Equal(got, want) {
							t.Fatalf("%s %s edns=%v: got %x, want %x", proto, name, edns, got, want)
						}
						select {
						case c := <-calls:
							t.Fatalf("managed AAAA reached upstream: %+v", c)
						default:
						}
					}
				}
			}
		})
	}
}

func TestSelectedIPv6DNSRelay(t *testing.T) {
	up := mockUpstream(t, func(_ string, p []byte) []byte { return answerWire(p, 42) })
	resolver, err := New(Config{Policy: PolicyTunnel, Tunnel: up, Dial: dialObserved(nil), IPv4Only: true})
	if err != nil { t.Fatal(err) }
	v4, err := Start(context.Background(), 8, resolver)
	if err != nil { t.Fatal(err) }
	defer v4.Close()
	v6, err := StartIPv6(context.Background(), 8, resolver, v4.Port())
	if err != nil { t.Fatal(err) }
	defer v6.Close()
	for _, proto := range []string{"udp", "tcp"} {
		q := questionWire(proto+".fixture.example", 7)
		if !bytes.Equal(queryRelay(t, v6, proto, q), answerWire(q, 42)) {
			t.Fatal("IPv4 reply missing over IPv6 loopback", proto)
		}
		q[len(q)-3] = 28
		reply := queryRelay(t, v6, proto, q)
		if len(reply) < 12 || reply[3]&15 != 0 || binary.BigEndian.Uint16(reply[6:8]) != 0 {
			t.Fatal("AAAA must remain empty", proto)
		}
	}
}
