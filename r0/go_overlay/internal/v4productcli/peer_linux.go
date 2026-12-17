//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"context"
	"crypto/rand"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"log"
	"net"
	"net/netip"
	"strconv"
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
func (c config) readOriginalUnderlay(peer netip.Addr,tunName string)(originalLinuxUnderlay,error){
    return readAndroidOriginalUnderlay(c,peer,tunName)
}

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
		if e := s.Control(func(fd uintptr) {
            sockErr = bindOriginalAndroidNetwork(int(fd),c.androidRoot.handle)
            if sockErr==nil { sockErr=unix.BindToDevice(int(fd),c.rawInterface) }
        }); e != nil {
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

type originalServerEndpoint struct {
	addr             netip.Addr
	mss, recordLimit uint16
	innerMTU         int
}

// Attach the immutable Rust family budget to a concrete OS address. The
// caller still needs a live exact listener proof before admitting a tuple.
func (c config) outerEndpointForAddress(addr netip.Addr) (originalServerEndpoint, bool) {
	if !usableOuterAddr(addr) || !c.serverAuto && addr != c.localIP || c.decoyTargetsServerAddress(addr) {
		return originalServerEndpoint{}, false
	}
	for _, ep := range c.serverEndpoints {
		if nativeOuterSameFamily(addr, ep.addr) {
			ep.addr = addr
			return ep, true
		}
	}
	return originalServerEndpoint{}, false
}

func (c config) withServerEndpoint(ep originalServerEndpoint) config {
	c.localIP, c.recordLimit = ep.addr, ep.recordLimit
	// One server TUN remains at the conservative shared OS MTU.
	return c
}

func (c config) decoyTargetsServerAddress(addr netip.Addr) bool {
	host, port, err := net.SplitHostPort(c.decoyTarget)
	if err != nil || port != strconv.Itoa(int(c.localPort)) {
		return false
	}
	target, err := netip.ParseAddr(host)
	return err == nil && target == addr
}

func (c config) logServerUnderlayBind(addr netip.Addr) {
	family := 4
	if nativeOuterIPv6(addr) {
		family = 6
	}
	log.Printf("V4_PUBLIC_SERVER_UNDERLAY_BIND interface=%s local_ip=%s mode=auto_interface_ipv%d port=%d nat_port_forward_required_if_behind_gateway",
		c.rawInterface, addr, family, c.localPort)
}

type originalServerAddress struct {
	addr      netip.Addr
	preferred bool
}

// Prefer IFA_LOCAL (IPv4 point-to-point IFA_ADDRESS names the remote), and
// preserve address flags from extended IFA_FLAGS rather than guessing via
// Interface.Addrs, which also includes addresses undergoing IPv6 DAD.
func parseOriginalServerAddress(m *syscall.NetlinkMessage, ifindex uint32) (originalServerAddress, bool, error) {
	if m.Header.Type != unix.RTM_NEWADDR || len(m.Data) < syscall.SizeofIfAddrmsg ||
		binary.NativeEndian.Uint32(m.Data[4:8]) != ifindex || m.Data[3] != unix.RT_SCOPE_UNIVERSE {
		return originalServerAddress{}, false, nil
	}
	family := m.Data[0]
	if family != unix.AF_INET && family != unix.AF_INET6 {
		return originalServerAddress{}, false, nil
	}
	attrs, err := syscall.ParseNetlinkRouteAttr(m)
	if err != nil {
		return originalServerAddress{}, false, err
	}
	flags := uint32(m.Data[2])
	var local, addr netip.Addr
	for _, a := range attrs {
		switch a.Attr.Type {
		case unix.IFA_LOCAL:
			local, _ = netip.AddrFromSlice(a.Value)
		case unix.IFA_ADDRESS:
			addr, _ = netip.AddrFromSlice(a.Value)
		case unix.IFA_FLAGS:
			if len(a.Value) != 4 {
				return originalServerAddress{}, false, fmt.Errorf("invalid Linux address flags")
			}
			flags = binary.NativeEndian.Uint32(a.Value)
		}
	}
	if local.IsValid() {
		addr = local
	}
	if !addr.IsGlobalUnicast() || (family == unix.AF_INET && !addr.Is4()) ||
		(family == unix.AF_INET6 && !nativeOuterIPv6(addr)) ||
		flags&(unix.IFA_F_TENTATIVE|unix.IFA_F_DADFAILED) != 0 ||
		(family == unix.AF_INET6 && flags&unix.IFA_F_TEMPORARY != 0) {
		return originalServerAddress{}, false, nil
	}
	return originalServerAddress{addr: addr, preferred: flags&unix.IFA_F_DEPRECATED == 0}, true, nil
}

func (c config) originalServerAddresses(ifindex uint32) ([]originalServerAddress, error) {
	raw, err := syscall.NetlinkRIB(syscall.RTM_GETADDR, syscall.AF_UNSPEC)
	if err != nil {
		return nil, fmt.Errorf("inspect addresses of server raw-interface %s: %w", c.rawInterface, err)
	}
	msgs, err := syscall.ParseNetlinkMessage(raw)
	if err != nil {
		return nil, err
	}
	var addresses []originalServerAddress
	for i := range msgs {
		addr, ok, err := parseOriginalServerAddress(&msgs[i], ifindex)
		if err != nil {
			return nil, err
		}
		if ok {
			addresses = append(addresses, addr)
		}
	}
	return addresses, nil
}

func originalServerAddressEvent(data []byte, ifindex uint32) bool {
	msgs, err := syscall.ParseNetlinkMessage(data)
	if err != nil { // resample rather than silently lose a possibly relevant notification
		return true
	}
	for _, m := range msgs {
		if (m.Header.Type == unix.RTM_NEWADDR || m.Header.Type == unix.RTM_DELADDR) &&
			len(m.Data) >= syscall.SizeofIfAddrmsg && binary.NativeEndian.Uint32(m.Data[4:8]) == ifindex {
			return true
		}
	}
	return false
}

// Subscribe BEFORE the first address dump. The caller can serve the ready
// family while the other completes DAD; no periodic address probes. Cancel
// and drain events to join the subscription before releasing its owner.
func watchOriginalServerAddresses(ctx context.Context, ifindex uint32) (<-chan struct{}, error) {
	fd, err := unix.Socket(unix.AF_NETLINK, unix.SOCK_RAW|unix.SOCK_CLOEXEC|unix.SOCK_NONBLOCK, unix.NETLINK_ROUTE)
	if err != nil {
		return nil, err
	}
	const groups = 0x10 | 0x100 // RTMGRP_IPV4_IFADDR | RTMGRP_IPV6_IFADDR
	if err = unix.Bind(fd, &unix.SockaddrNetlink{Family: unix.AF_NETLINK, Groups: groups}); err != nil {
		_ = unix.Close(fd)
		return nil, err
	}
	events := make(chan struct{}, 1)
	go func() {
		defer close(events)
		defer unix.Close(fd)
		var buf [8192]byte
		poll := []unix.PollFd{{Fd: int32(fd), Events: unix.POLLIN}}
		for ctx.Err() == nil {
			n, err := unix.Poll(poll, 250) // finite cancellation/join, not a rescan timer
			if errors.Is(err, unix.EINTR) {
				continue
			}
			if err != nil || poll[0].Revents&(unix.POLLHUP|unix.POLLNVAL) != 0 {
				return
			}
			if n == 0 {
				continue
			}
			changed := false
			for i := 0; i < 64; i++ {
				length, _, err := unix.Recvfrom(fd, buf[:], unix.MSG_DONTWAIT)
				if errors.Is(err, unix.EAGAIN) {
					break
				}
				if errors.Is(err, unix.EINTR) {
					continue
				}
				if errors.Is(err, unix.ENOBUFS) {
					changed = true // kernel lost a notification, force a fresh snapshot
					break
				}
				if err != nil || length == 0 {
					return
				}
				changed = changed || originalServerAddressEvent(buf[:length], ifindex)
			}
			if changed {
				select {
				case events <- struct{}{}:
				default:
				}
			}
		}
	}()
	return events, nil
}
