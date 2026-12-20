//go:build linux

package dnsnative

import (
	"context"
	"errors"
	"net"
	"net/netip"
	"syscall"
	"unsafe"
)

// StartSystem accepts plain DNS intercepted by the local-origin RPDB rules.
// These sockets are strictly loopback-bound; no upstream DNS is sent over IPv6.
// UDP replies keep the DNS socket's original peer address without NAT.
func StartSystem(ctx context.Context, generation uint64, resolver *Resolver, ipv6 bool, replyMark int) (*Relay, error) {
	if ctx == nil || generation == 0 || resolver == nil || !resolver.cfg.IPv4Only || replyMark == 0 {
		return nil, ErrInvalid
	}
	family, host, level, transparent, pktRecv, pktSend := "4", "0.0.0.0", syscall.IPPROTO_IP, 19, syscall.IP_PKTINFO, syscall.IP_PKTINFO
	if ipv6 {
		family, host, level, transparent, pktRecv, pktSend = "6", "::", syscall.IPPROTO_IPV6, 75, syscall.IPV6_RECVPKTINFO, syscall.IPV6_PKTINFO
	}
	addr := netip.AddrPortFrom(netip.MustParseAddr(host), 53)
	lc := net.ListenConfig{Control: func(network, _ string, raw syscall.RawConn) error {
		var e error
		if err := raw.Control(func(fd uintptr) {
			s := int(fd)
			if e = syscall.SetsockoptString(s, syscall.SOL_SOCKET, syscall.SO_BINDTODEVICE, "lo"); e != nil {
				return
			}
			if e = syscall.SetsockoptInt(s, level, transparent, 1); e != nil {
				return
			}
			if ipv6 {
				if e = syscall.SetsockoptInt(s, syscall.SOL_SOCKET, syscall.SO_MARK, replyMark); e != nil {
					return
				}
			}
			if network == "udp"+family {
				e = syscall.SetsockoptInt(s, level, pktRecv, 1)
			}
		}); err != nil {
			return err
		}
		return e
	}}
	stream, e := lc.Listen(ctx, "tcp"+family, addr.String())
	if e != nil {
		return nil, e
	}
	packet, e := lc.ListenPacket(ctx, "udp"+family, addr.String())
	if e != nil {
		return nil, errors.Join(e, stream.Close())
	}
	udp := packet.(*net.UDPConn)
	transport := &relayPacketIO{
		read: func(buf []byte) (int, netip.AddrPort, netip.Addr, error) {
			var oob [96]byte
			n, cn, flags, peer, e := udp.ReadMsgUDPAddrPort(buf, oob[:])
			if e != nil {
				return 0, peer, netip.Addr{}, e
			}
			if flags&(syscall.MSG_TRUNC|syscall.MSG_CTRUNC) != 0 {
				return 0, peer, netip.Addr{}, nil
			}
			controls, e := syscall.ParseSocketControlMessage(oob[:cn])
			if e != nil {
				return 0, peer, netip.Addr{}, nil
			}
			for _, c := range controls {
				if int(c.Header.Level) != level || int(c.Header.Type) != pktSend {
					continue
				}
				if ipv6 && len(c.Data) == 20 {
					return n, peer, netip.AddrFrom16([16]byte(c.Data[:16])), nil
				}
				if !ipv6 && len(c.Data) == 12 {
					return n, peer, netip.AddrFrom4([4]byte(c.Data[8:12])), nil
				}
			}
			return 0, peer, netip.Addr{}, nil
		},
		write: func(buf []byte, peer netip.AddrPort, source netip.Addr) (int, error) {
			if !source.IsValid() || source.Is6() != ipv6 {
				return 0, ErrInvalid
			}
			// A uint64 buffer keeps the cmsghdr aligned on all supported ABIs.
			var storage [8]uint64
			b := unsafe.Slice((*byte)(unsafe.Pointer(&storage[0])), int(unsafe.Sizeof(storage)))
			n := 12
			if ipv6 {
				n = 20
			}
			hdr := (*syscall.Cmsghdr)(unsafe.Pointer(&b[0]))
			hdr.Level, hdr.Type = int32(level), int32(pktSend)
			hdr.SetLen(syscall.CmsgLen(n))
			offset := syscall.CmsgLen(0)
			if ipv6 {
				a := source.As16()
				copy(b[offset:], a[:])
			} else {
				a := source.As4()
				copy(b[offset+4:], a[:]) // ipi_spec_dst
			}
			n, _, err := udp.WriteMsgUDPAddrPort(buf, b[:syscall.CmsgSpace(n)], peer)
			return n, err
		},
	}
	return startRelay(ctx, generation, resolver, stream.(*net.TCPListener), udp, addr, transport)
}
