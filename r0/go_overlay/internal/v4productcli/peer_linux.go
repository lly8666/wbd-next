//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"context"
	"crypto/rand"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"net"
	"net/netip"
	"strings"
	"syscall"
	"time"

	"golang.org/x/net/dns/dnsmessage"
	"golang.org/x/sys/unix"
)

// A hostname is the cold transport target, never the TLS server name. No
// system search suffix, nameserver list, hosts-file or public DNS fallback.
func validPeerName(name string) bool {
	name = strings.TrimSuffix(name, ".")
	if len(name) == 0 || len(name) > 253 {
		return false
	}
	hasLetter := false
	for _, label := range strings.Split(name, ".") {
		if len(label) == 0 || len(label) > 63 || label[0] == '-' || label[len(label)-1] == '-' {
			return false
		}
		for _, c := range label {
			switch {
			case c >= 'A' && c <= 'Z' || c >= 'a' && c <= 'z':
				hasLetter = true
			case c >= '0' && c <= '9' || c == '-':
			default:
				return false
			}
		}
	}
	return hasLetter
}
func usableOuterAddr(a netip.Addr) bool {
	return a.IsValid() && a.Zone() == "" && !a.Is4In6() && !a.IsUnspecified() && !a.IsMulticast() &&
		(!a.Is6() || a.IsGlobalUnicast())
}
func (c *config) configurePeer(target, resolver string) error {
	if resolver != "" {
		ip, err := netip.ParseAddr(resolver)
		if err != nil || !usableOuterAddr(ip) || !ip.IsGlobalUnicast() {
			return fmt.Errorf("dns.direct requires one numeric unicast resolver")
		}
		c.directDNS = ip
	}
	if ip, err := netip.ParseAddr(target); err == nil {
		if !usableOuterAddr(ip) || c.localIP.IsValid() && !nativeOuterSameFamily(c.localIP, ip) {
			return fmt.Errorf("peer-ip must be a native unicast IP matching the local address family")
		}
		c.peerIP = ip
		return nil
	}
	if !validPeerName(target) {
		return fmt.Errorf("peer-ip requires a bare IPv4, IPv6 or DNS name")
	}
	if !c.directDNS.IsValid() {
		return fmt.Errorf("peer-ip hostname requires one numeric --dns.direct")
	}
	c.peerName = strings.TrimSuffix(target, ".")
	return nil
}

// Only a cold start, or an owner-free retry, chooses a new numeric peer.
// Prefer usable IPv4 routes for dual records. An explicit local address
// selects its own family, including an IPv6-only NIC.
func originalClientPath(ctx context.Context, c config,
	lookup func(context.Context, config, dnsmessage.Type) ([]netip.Addr, error),
	route func(netip.Addr, string) (originalLinuxUnderlay, error),
) (originalLinuxUnderlay, error) {
	if c.peerName == "" {
		return route(c.peerIP, c.tunName)
	}
	ctx, cancel := context.WithTimeout(ctx, 5*time.Second)
	defer cancel()
	var failure error
	for _, qtype := range []dnsmessage.Type{dnsmessage.TypeA, dnsmessage.TypeAAAA} {
		if c.localIP.IsValid() && c.localIP.Is4() != (qtype == dnsmessage.TypeA) {
			continue
		}
		// Do not spend the entire cold deadline on an unanswered A query.
		queryCtx, done := context.WithTimeout(ctx, 2500*time.Millisecond)
		ips, err := lookup(queryCtx, c, qtype)
		done()
		if err != nil {
			failure = err
			continue
		}
		for _, peer := range ips {
			if err := ctx.Err(); err != nil {
				return originalLinuxUnderlay{}, err
			}
			if !usableOuterAddr(peer) || !peer.IsGlobalUnicast() || peer.Is4() != (qtype == dnsmessage.TypeA) {
				continue
			}
			path, e := route(peer, c.tunName)
			if e == nil && path.valid() {
				return path, nil
			}
			failure = e
		}
	}
	if failure == nil {
		failure = errors.New("no usable address for the selected family")
	}
	return originalLinuxUnderlay{}, fmt.Errorf("physical DNS for %s: %w", c.peerName, failure)
}

// One explicitly configured endpoint, one physical device. A verified TC
// response alone permits TCP DNS to the very same endpoint; neither socket
// is a DATA carrier and both are closed before the original TLS handshake.
func lookupOriginalPeer(ctx context.Context, c config, qtype dnsmessage.Type) ([]netip.Addr, error) {
	name, err := dnsmessage.NewName(c.peerName + ".")
	if err != nil {
		return nil, err
	}
	var random [2]byte
	if _, err = rand.Read(random[:]); err != nil {
		return nil, err
	}
	id := binary.BigEndian.Uint16(random[:])
	question := dnsmessage.Question{Name: name, Type: qtype, Class: dnsmessage.ClassINET}
	msg := dnsmessage.Message{Header: dnsmessage.Header{ID: id, RecursionDesired: true}, Questions: []dnsmessage.Question{question}}
	query, err := msg.Pack()
	if err != nil {
		return nil, err
	}
	dialer := net.Dialer{Control: func(_, _ string, s syscall.RawConn) error {
		var sockErr error
		if e := s.Control(func(fd uintptr) { sockErr = unix.BindToDevice(int(fd), c.rawInterface) }); e != nil {
			return e
		}
		return sockErr
	}}
	endpoint := netip.AddrPortFrom(c.directDNS, 53).String()
	exchange := func(network string) ([]byte, error) {
		conn, e := dialer.DialContext(ctx, network, endpoint)
		if e != nil {
			return nil, e
		}
		defer conn.Close()
		if deadline, ok := ctx.Deadline(); ok {
			if e = conn.SetDeadline(deadline); e != nil {
				return nil, e
			}
		}
		const limit = 4096
		if network == "udp" {
			if _, e = conn.Write(query); e != nil {
				return nil, e
			}
			b := make([]byte, limit+1)
			n, e := conn.Read(b)
			if e != nil {
				return nil, e
			}
			if n > limit {
				return nil, errors.New("oversized DNS response")
			}
			return b[:n], nil
		}
		if _, e = conn.Write(append(binary.BigEndian.AppendUint16(nil, uint16(len(query))), query...)); e != nil {
			return nil, e
		}
		var size [2]byte
		if _, e = io.ReadFull(conn, size[:]); e != nil {
			return nil, e
		}
		n := binary.BigEndian.Uint16(size[:])
		if n > limit {
			return nil, errors.New("oversized TCP DNS response")
		}
		b := make([]byte, n)
		_, e = io.ReadFull(conn, b)
		return b, e
	}
	wire, err := exchange("udp")
	if err != nil {
		return nil, err
	}
	ips, truncated, err := originalPeerAnswers(wire, id, question)
	if err != nil || !truncated {
		return ips, err
	}
	wire, err = exchange("tcp")
	if err != nil {
		return nil, err
	}
	ips, truncated, err = originalPeerAnswers(wire, id, question)
	if truncated {
		return nil, errors.New("truncated TCP DNS response")
	}
	return ips, err
}

func originalPeerAnswers(wire []byte, id uint16, expected dnsmessage.Question) ([]netip.Addr, bool, error) {
	var p dnsmessage.Parser
	h, err := p.Start(wire)
	if err != nil || !h.Response || h.OpCode != 0 || h.ID != id {
		return nil, false, errors.New("invalid DNS response")
	}
	q, err := p.Question()
	if err != nil || q.Class != dnsmessage.ClassINET || q.Type != expected.Type || !strings.EqualFold(q.Name.String(), expected.Name.String()) {
		return nil, false, errors.New("DNS question mismatch")
	}
	if _, err = p.Question(); err != dnsmessage.ErrSectionDone {
		return nil, false, errors.New("ambiguous DNS question")
	}
	if h.Truncated {
		return nil, true, nil
	}
	if h.RCode != dnsmessage.RCodeSuccess {
		return nil, false, fmt.Errorf("DNS response code %v", h.RCode)
	}
	aliases := map[string]string{}
	addresses := map[string][]netip.Addr{}
	for i := 0; ; i++ {
		rr, e := p.Answer()
		if e == dnsmessage.ErrSectionDone {
			break
		}
		if e != nil || i >= 16 {
			return nil, false, errors.New("invalid or excessive DNS answers")
		}
		if rr.Header.Class != dnsmessage.ClassINET {
			continue
		}
		owner := strings.ToLower(rr.Header.Name.String())
		switch r := rr.Body.(type) {
		case *dnsmessage.CNAMEResource:
			aliases[owner] = strings.ToLower(r.CNAME.String())
		case *dnsmessage.AResource:
			if q.Type == dnsmessage.TypeA {
				addresses[owner] = append(addresses[owner], netip.AddrFrom4(r.A))
			}
		case *dnsmessage.AAAAResource:
			ip := netip.AddrFrom16(r.AAAA)
			if q.Type == dnsmessage.TypeAAAA && !ip.Is4In6() {
				addresses[owner] = append(addresses[owner], ip)
			}
		}
	}
	owner := strings.ToLower(q.Name.String())
	for depth := 0; depth <= 8; depth++ {
		next, ok := aliases[owner]
		if !ok {
			return addresses[owner], false, nil
		}
		owner = next
	}
	return nil, false, errors.New("excessive DNS alias chain")
}
