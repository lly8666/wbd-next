//go:build linux

package rootjournal

import (
	"bytes"
	"encoding/binary"
	"errors"
	"net/netip"

	"golang.org/x/sys/unix"
)

const coneCTMark = 8
const coneCTMarkMask = 21

func coneFilter(mark uint32) []byte {
	out := dnsCTAttrU32([]byte{unix.AF_INET, 0, 0, 0}, coneCTMark, mark)
	return dnsCTAttrU32(out, coneCTMarkMask, 0xffffffff)
}

func coneUDPTuple(tuple []byte) (netip.AddrPort, netip.AddrPort, bool) {
	var zero netip.AddrPort
	base, err := dnsCTAttributes(tuple)
	if err != nil {
		return zero, zero, false
	}
	ip, err := dnsCTAttributes(base[dnsCTTupleIP])
	if err != nil || len(ip[dnsCTIPv4Src]) != 4 || len(ip[dnsCTIPv4Dst]) != 4 {
		return zero, zero, false
	}
	p, err := dnsCTAttributes(base[dnsCTTupleProto])
	if err != nil || !bytes.Equal(p[dnsCTProtoNum], []byte{unix.IPPROTO_UDP}) ||
		len(p[dnsCTProtoSrc]) != 2 || len(p[dnsCTProtoDst]) != 2 {
		return zero, zero, false
	}
	from := netip.AddrPortFrom(netip.AddrFrom4([4]byte(ip[dnsCTIPv4Src])), binary.BigEndian.Uint16(p[dnsCTProtoSrc]))
	to := netip.AddrPortFrom(netip.AddrFrom4([4]byte(ip[dnsCTIPv4Dst])), binary.BigEndian.Uint16(p[dnsCTProtoDst]))
	return from, to, from.Port() != 0 && to.Port() != 0
}

func coneCTDelete(data []byte, mark uint32, inside netip.Prefix, lease netip.Addr,
	mapped netip.AddrPort, external uint16) ([]byte, error) {
	if len(data) < 4 || data[0] != unix.AF_INET || data[1] != 0 {
		return nil, errors.New("invalid tether cone connection family")
	}
	m, err := dnsCTAttributes(data[4:])
	if err != nil {
		return nil, err
	}
	if v := m[coneCTMark]; len(v) != 4 || binary.BigEndian.Uint32(v) != mark {
		return nil, nil // no possibility of deleting an unrelated conntrack entry
	}
	src, dst, origOK := coneUDPTuple(m[dnsCTOrig])
	replySrc, replyDst, replyOK := coneUDPTuple(m[dnsCTReply])
	if !origOK || !replyOK || len(m[dnsCTID]) != 4 || len(m[dnsCTStatus]) != 4 {
		return nil, errors.New("invalid owned tether cone UDP tuple")
	}
	bits := binary.BigEndian.Uint32(m[dnsCTStatus])
	var client, public netip.AddrPort
	switch {
	case inside.Contains(src.Addr()) && replyDst.Addr() == lease && bits&16 != 0: // IPS_SRC_NAT
		client, public = src, replyDst
	case inside.Contains(replySrc.Addr()) && dst.Addr() == lease && bits&32 != 0: // IPS_DST_NAT
		client, public = replySrc, dst
	default:
		return nil, nil
	}
	if mapped.IsValid() && (mapped != client || external != public.Port()) {
		return nil, nil
	}
	out := dnsCTAttr([]byte{unix.AF_INET, 0, 0, 0}, dnsCTOrig|dnsCTNested, m[dnsCTOrig])
	out = dnsCTAttr(out, dnsCTID, m[dnsCTID])
	if zone, ok := m[dnsCTZone]; ok {
		if len(zone) != 2 {
			return nil, errors.New("invalid tether cone conntrack zone")
		}
		out = dnsCTAttr(out, dnsCTZone, zone)
	}
	return out, nil
}

// Check that the exact mark is unoccupied and that the kernel accepts a
// filtered conntrack read, before installing any live translations.
func CheckTetherConeMark(mark uint32) error {
	if mark == 0 {
		return errors.New("missing sharing cone mark")
	}
	n, err := openDNSNetlinkFamily(unix.NETLINK_NETFILTER)
	if err != nil {
		return err
	}
	defer unix.Close(n.fd)
	return n.requestNetlink(dnsCTGet, unix.NLM_F_DUMP, dnsCTNew, unix.NLM_F_DUMP_FILTERED, coneFilter(mark), func(b []byte) error {
		return errors.New("sharing cone conntrack label in use or filter unavailable")
	})
}

// Only closed/suspended owned mappings are retired, by exact original
// tuple + live kernel ID + scope. Never flush a system conntrack table.
func RetireTetherConeUDP(mark uint32, inside netip.Prefix, lease netip.Addr,
	mapped netip.AddrPort, external uint16) error {
	if mark == 0 || !inside.IsValid() || !inside.Addr().Is4() || !lease.Is4() {
		return errors.New("invalid tether cone retirement")
	}
	n, err := openDNSNetlinkFamily(unix.NETLINK_NETFILTER)
	if err != nil {
		return err
	}
	defer unix.Close(n.fd)
	var requests [][]byte
	err = n.requestNetlink(dnsCTGet, unix.NLM_F_DUMP, dnsCTNew, unix.NLM_F_DUMP_FILTERED, coneFilter(mark), func(b []byte) error {
		row, err := coneCTDelete(b, mark, inside, lease, mapped, external)
		if row != nil {
			if len(requests) >= 32768 {
				return errors.New("tether cone retirement bound exceeded")
			}
			requests = append(requests, row)
		}
		return err
	})
	if err != nil {
		return err
	}
	for _, row := range requests {
		err = n.requestNetlink(dnsCTDelete, unix.NLM_F_ACK, 0, 0, row, nil)
		if err != nil && !errors.Is(err, unix.ENOENT) {
			return err
		}
	}
	return nil
}

// An Android legacy path uses stock conntrack idle expiry for already
// established outbound translations. Returning-only connections cannot
// renew the endpoint-independent allocation.
func ActiveTetherConeUDP(mark uint32, inside netip.Prefix, lease netip.Addr) (map[netip.AddrPort]bool, error) {
	out := map[netip.AddrPort]bool{}
	n, err := openDNSNetlinkFamily(unix.NETLINK_NETFILTER)
	if err != nil {
		return nil, err
	}
	defer unix.Close(n.fd)
	err = n.requestNetlink(dnsCTGet, unix.NLM_F_DUMP, dnsCTNew, unix.NLM_F_DUMP_FILTERED, coneFilter(mark), func(b []byte) error {
		if len(b) < 4 || b[0] != unix.AF_INET {
			return errors.New("invalid tether cone family")
		}
		m, e := dnsCTAttributes(b[4:])
		if e != nil {
			return e
		}
		if v := m[coneCTMark]; len(v) != 4 || binary.BigEndian.Uint32(v) != mark {
			return nil
		}
		if v := m[dnsCTStatus]; len(v) != 4 || binary.BigEndian.Uint32(v)&16 == 0 {
			return nil
		}
		a, _, first := coneUDPTuple(m[dnsCTOrig])
		_, d, last := coneUDPTuple(m[dnsCTReply])
		if first && last && inside.Contains(a.Addr()) && d.Addr() == lease {
			out[a] = true
		}
		return nil
	})
	return out, err
}
