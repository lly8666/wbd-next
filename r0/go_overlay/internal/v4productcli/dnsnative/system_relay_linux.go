//go:build linux

package dnsnative

import (
	"context"
	"encoding/binary"
	"fmt"
	"errors"
	"net"
	"net/netip"
	"syscall"
	"unsafe"
)

// StartSystem accepts plain DNS intercepted by the local-origin RPDB rules.
// The transparent listener is scoped to the nominated device at a private
// high port; the kernel's TPROXY hook retains the original peer tuple.
// UDP replies use a separate raw send-only socket, so dnsmasq may own :53
// and the receiving application still sees its requested server address:53.
func StartSystem(ctx context.Context, generation uint64, resolver *Resolver, ipv6 bool, replyMark int, iface string, port uint16) (*Relay, error) {
	if ctx == nil || generation == 0 || resolver == nil || !resolver.cfg.IPv4Only || iface == "" || (port != 0 && port < 49152) {
		return nil, ErrInvalid
	}
	family, host, level, transparent, pktRecv, pktSend := "4", "0.0.0.0", syscall.IPPROTO_IP, 19, syscall.IP_PKTINFO, syscall.IP_PKTINFO
	if ipv6 {
		family, host, level, transparent, pktRecv, pktSend = "6", "::", syscall.IPPROTO_IPV6, 75, syscall.IPV6_RECVPKTINFO, syscall.IPV6_PKTINFO
	}
	addr := netip.AddrPortFrom(netip.MustParseAddr(host), port)
	lc := net.ListenConfig{Control: func(network, _ string, raw syscall.RawConn) error {
		var e error
		if err := raw.Control(func(fd uintptr) {
			s := int(fd)
			if e = syscall.SetsockoptString(s, syscall.SOL_SOCKET, syscall.SO_BINDTODEVICE, iface); e != nil {
				return
			}
			if e = syscall.SetsockoptInt(s, level, transparent, 1); e != nil {
				return
			}
			if replyMark != 0 {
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
		return nil, fmt.Errorf("tcp%s bind: %w", family, e)
    }
    bound := uint16(stream.Addr().(*net.TCPAddr).Port)
    if bound < 49152 {
        return nil, errors.Join(ErrInvalid, stream.Close())
    }
    addr = netip.AddrPortFrom(addr.Addr(), bound)
    packet, e := lc.ListenPacket(ctx, "udp"+family, addr.String())
	if e != nil {
		return nil, errors.Join(fmt.Errorf("udp%s bind: %w", family, e), stream.Close())
    }
    fd, e := openSystemReplySocket(ipv6, level, transparent, iface, replyMark)
    if e != nil {
        return nil, errors.Join(fmt.Errorf("udp%s reply socket: %w", family, e), stream.Close(), packet.Close())
    }
    udp := packet.(*net.UDPConn)
	transport := &relayPacketIO{
        close: func() error { return syscall.Close(fd) },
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
            // Per-socket source port is the private relay port. Supply the
            // original DNS source port in the UDP header instead, without a
            // second :53 listener or IPv6 NAT.
            if peer.Port() == 0 || peer.Addr().Is6() != ipv6 || len(buf) > MaxQuery { return 0, ErrInvalid }
            data := make([]byte, 8+len(buf))
            binary.BigEndian.PutUint16(data, 53)
            binary.BigEndian.PutUint16(data[2:], peer.Port())
            binary.BigEndian.PutUint16(data[4:], uint16(len(data)))
            copy(data[8:], buf)
            var dst syscall.Sockaddr
            if ipv6 {
                dst = &syscall.SockaddrInet6{Addr: peer.Addr().As16()}
                if peer.Addr().Zone() != "" {
                    zone, e := net.InterfaceByName(peer.Addr().Zone())
                    if e != nil { return 0, e }
                    dst.(*syscall.SockaddrInet6).ZoneId = uint32(zone.Index)
                }
            } else {
                dst = &syscall.SockaddrInet4{Addr: peer.Addr().As4()}
                binary.BigEndian.PutUint16(data[6:], systemUDP4Checksum(source.As4(), peer.Addr().As4(), data))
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
            sent, err := syscall.SendmsgN(fd, data, b[:syscall.CmsgSpace(n)], dst, syscall.MSG_DONTWAIT)
            if err != nil { return 0, err }
            return sent-8, nil
		},
	}
	return startRelay(ctx, generation, resolver, stream.(*net.TCPListener), udp, addr, transport)
}

func openSystemReplySocket(v6 bool, level, transparent int, iface string, mark int) (int, error) {
    af:=syscall.AF_INET
    if v6 { af=syscall.AF_INET6 }
    fd,e:=syscall.Socket(af,syscall.SOCK_RAW|syscall.SOCK_CLOEXEC|syscall.SOCK_NONBLOCK,syscall.IPPROTO_UDP)
    if e!=nil { return -1,e }
    fail:=func(e error)(int,error){ _=syscall.Close(fd);return -1,e }
    if e=syscall.SetsockoptString(fd,syscall.SOL_SOCKET,syscall.SO_BINDTODEVICE,iface); e!=nil { return fail(e) }
    if e=syscall.SetsockoptInt(fd,level,transparent,1); e!=nil { return fail(e) }
    if mark!=0 {
        if e=syscall.SetsockoptInt(fd,syscall.SOL_SOCKET,syscall.SO_MARK,mark); e!=nil { return fail(e) }
    }
    if v6 {
        // The Linux IPv6 raw socket fills the mandatory UDP checksum using
        // the actual source chosen by the packet-info control message.
        if e=syscall.SetsockoptInt(fd,syscall.IPPROTO_IPV6,7,6); e!=nil { return fail(e) }
    }
    // It is a send-only socket; never retain a receive queue of UDP copies.
    if e=systemRawSendOnly(fd); e!=nil { return fail(e) }
    return fd,nil
}
func systemUDP4Checksum(a,b [4]byte,data []byte) uint16 {
    sum:=uint32(binary.BigEndian.Uint16(a[:2]))+uint32(binary.BigEndian.Uint16(a[2:]))+
        uint32(binary.BigEndian.Uint16(b[:2]))+uint32(binary.BigEndian.Uint16(b[2:]))+
        uint32(syscall.IPPROTO_UDP)+uint32(len(data))
    for len(data)>=2 { sum+=uint32(binary.BigEndian.Uint16(data));data=data[2:] }
    if len(data)>0 { sum+=uint32(data[0])<<8 }
    for sum>>16!=0 { sum=(sum&65535)+(sum>>16) }
    result:=^uint16(sum)
    if result==0 { return 65535 }
    return result
}
func systemRawSendOnly(fd int) error {
    // SO_ATTACH_FILTER cBPF: one RET 0 instruction drops receive copies.
    ins:=syscall.SockFilter{Code:6}
    program:=syscall.SockFprog{Len:1,Filter:&ins}
    _,_,e:=syscall.Syscall6(syscall.SYS_SETSOCKOPT,uintptr(fd),syscall.SOL_SOCKET,26,
        uintptr(unsafe.Pointer(&program)),unsafe.Sizeof(program),0)
    if e!=0 { return e }
    return nil
}
