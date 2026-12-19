//go:build linux

package rootjournal

import (
	"bytes"
	"encoding/binary"
	"errors"

	"golang.org/x/sys/unix"
)

// Linux UAPI: NFNL_SUBSYS_CTNETLINK, nfnetlink_conntrack.h and the
// CTA_FILTER_F_CTA_* mask in net/netfilter/nf_internals.h.
const (
	dnsCTNew         = 1 << 8
	dnsCTGet         = dnsCTNew | 1
	dnsCTDelete      = dnsCTNew | 2
	dnsCTOrig        = 1
	dnsCTReply       = 2
	dnsCTStatus      = 3
	dnsCTID          = 12
	dnsCTZone        = 18
	dnsCTFilter      = 25
	dnsCTStatusMask  = 26
	dnsCTTupleIP     = 1
	dnsCTTupleProto  = 2
	dnsCTIPv4Src     = 1
	dnsCTIPv4Dst     = 2
	dnsCTProtoNum    = 1
	dnsCTProtoSrc    = 2
	dnsCTProtoDst    = 3
	dnsCTOrigFlags   = 1
	dnsCTReplyFlags  = 2
	dnsCTMaskIPSrc   = 1 << 0
	dnsCTMaskProto   = 1 << 3
	dnsCTMaskSrcPort = 1 << 4
	dnsCTMaskDstPort = 1 << 5
	dnsCTDestNAT     = 1 << 5
	dnsCTNested      = 1 << 15
	dnsCTTypeMask    = 0x3fff
)

var dnsCTLoop4 = [4]byte{127, 0, 0, 1}

func dnsCTAttr(dst []byte, t uint16, value []byte) []byte {
	n := 4 + len(value)
	dst = binary.NativeEndian.AppendUint16(dst, uint16(n))
	dst = binary.NativeEndian.AppendUint16(dst, t)
	dst = append(dst, value...)
	var pad [3]byte
	return append(dst, pad[:(-n)&3]...)
}

func dnsCTAttrU16(dst []byte, typ, value uint16) []byte {
	return dnsCTAttr(dst, typ, binary.BigEndian.AppendUint16(nil, value))
}

func dnsCTAttrU32(dst []byte, typ uint16, value uint32) []byte {
	return dnsCTAttr(dst, typ, binary.BigEndian.AppendUint32(nil, value))
}

func dnsCTAttributes(data []byte) (map[uint16][]byte, error) {
	out := make(map[uint16][]byte)
	for len(data) != 0 {
		if len(data) < 4 {
			return nil, errors.New("short DNS conntrack attribute")
		}
		n := int(binary.NativeEndian.Uint16(data))
		t := binary.NativeEndian.Uint16(data[2:]) & dnsCTTypeMask
		padded := (n + 3) &^ 3
		if n < 4 || padded > len(data) {
			return nil, errors.New("invalid DNS conntrack attribute")
		}
		if t != 0 {
			if _, seen := out[t]; seen {
				return nil, errors.New("duplicate DNS conntrack attribute")
			}
			out[t] = data[4:n]
		}
		data = data[padded:]
	}
	return out, nil
}

func dnsCTUDPFilter(port uint16) []byte {
	// Only IPv4, UDP/53 in the original direction, and replies from
	// this exact private REDIRECT endpoint. No unfiltered table read.
	proto := []byte{unix.IPPROTO_UDP}
	orig := dnsCTAttr(nil, dnsCTProtoNum, proto)
	orig = dnsCTAttrU16(orig, dnsCTProtoDst, 53)
	out := dnsCTAttr([]byte{unix.AF_INET, 0, 0, 0}, dnsCTOrig|dnsCTNested,
		dnsCTAttr(nil, dnsCTTupleProto|dnsCTNested, orig))
	reply := dnsCTAttr(nil, dnsCTProtoNum, proto)
	reply = dnsCTAttrU16(reply, dnsCTProtoSrc, port)
	ip := dnsCTAttr(nil, dnsCTIPv4Src, dnsCTLoop4[:])
	tuple := dnsCTAttr(nil, dnsCTTupleIP|dnsCTNested, ip)
	tuple = dnsCTAttr(tuple, dnsCTTupleProto|dnsCTNested, reply)
	out = dnsCTAttr(out, dnsCTReply|dnsCTNested, tuple)
	flags := dnsCTAttr(nil, dnsCTOrigFlags, dnsU32(dnsCTMaskProto|dnsCTMaskDstPort))
	flags = dnsCTAttr(flags, dnsCTReplyFlags, dnsU32(dnsCTMaskIPSrc|dnsCTMaskProto|dnsCTMaskSrcPort))
	out = dnsCTAttr(out, dnsCTFilter|dnsCTNested, flags)
	out = dnsCTAttrU32(out, dnsCTStatus, dnsCTDestNAT)
	return dnsCTAttrU32(out, dnsCTStatusMask, dnsCTDestNAT)
}

func dnsCTCheckUDP(port uint16, tuple []byte, reply bool) bool {
	parts, err := dnsCTAttributes(tuple)
	if err != nil {
		return false
	}
	ip, err := dnsCTAttributes(parts[dnsCTTupleIP])
	if err != nil || len(ip[dnsCTIPv4Src]) != 4 || len(ip[dnsCTIPv4Dst]) != 4 {
		return false
	}
	p, err := dnsCTAttributes(parts[dnsCTTupleProto])
	if err != nil || !bytes.Equal(p[dnsCTProtoNum], []byte{unix.IPPROTO_UDP}) ||
		len(p[dnsCTProtoSrc]) != 2 || len(p[dnsCTProtoDst]) != 2 {
		return false
	}
	if reply {
		return bytes.Equal(ip[dnsCTIPv4Src], dnsCTLoop4[:]) && binary.BigEndian.Uint16(p[dnsCTProtoSrc]) == port
	}
	return binary.BigEndian.Uint16(p[dnsCTProtoDst]) == 53
}

func dnsCTUDPDelete(data []byte, port uint16) ([]byte, error) {
	if len(data) < 4 || data[0] != unix.AF_INET || data[1] != 0 {
		return nil, errors.New("unexpected DNS conntrack family")
	}
	a, err := dnsCTAttributes(data[4:])
	if err != nil {
		return nil, err
	}
	if len(a[dnsCTStatus]) != 4 || binary.BigEndian.Uint32(a[dnsCTStatus])&dnsCTDestNAT == 0 ||
		len(a[dnsCTID]) != 4 || !dnsCTCheckUDP(port, a[dnsCTOrig], false) || !dnsCTCheckUDP(port, a[dnsCTReply], true) {
		return nil, errors.New("DNS conntrack entry does not belong to the withdrawn listener")
	}
	// Linux deletion uses the original exact tuple. Insist on the returned
	// ID too, so a kernel timeout plus tuple reuse cannot delete a new flow.
	out := dnsCTAttr([]byte{unix.AF_INET, 0, 0, 0}, dnsCTOrig|dnsCTNested, a[dnsCTOrig])
	out = dnsCTAttr(out, dnsCTID, a[dnsCTID])
	if zone, ok := a[dnsCTZone]; ok {
		if len(zone) != 2 {
			return nil, errors.New("invalid DNS conntrack zone")
		}
		out = dnsCTAttr(out, dnsCTZone, zone)
	}
	return out, nil
}

// This is cold teardown only. Existing managed DNS routing, negotiation and
// the per-packet path remain untouched. Unsupported kernels leave their
// mappings to expire; the caller still completes its existing route Stop.
func retireManagedDNSUDP4(port uint16) (int, error) {
	n, err := openDNSNetlinkFamily(unix.NETLINK_NETFILTER)
	if err != nil {
		return 0, err
	}
	defer unix.Close(n.fd)
	var entries [][]byte
	if err := n.requestNetlink(dnsCTGet, unix.NLM_F_DUMP, dnsCTNew, unix.NLM_F_DUMP_FILTERED, dnsCTUDPFilter(port),
		func(data []byte) error {
			req, err := dnsCTUDPDelete(data, port)
			if err == nil {
				entries = append(entries, req)
			}
			return err
		}); err != nil {
		return 0, err
	}
	retired := 0
	for _, req := range entries {
		err := n.requestNetlink(dnsCTDelete, unix.NLM_F_ACK, 0, 0, req, nil)
		if err != nil && !errors.Is(err, unix.ENOENT) {
			return retired, err
		}
		if err == nil {
			retired++
		}
	}
	return retired, nil
}
