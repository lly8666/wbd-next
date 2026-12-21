//go:build linux

package rootjournal

import (
	"encoding/binary"
	"errors"
	"net/netip"
	"os"
	"sync"

	"golang.org/x/sys/unix"
)

type TetherProbeTapResult struct {
	Received, OtherSource bool
	Last                  netip.Addr
}
type TetherProbeTap struct {
	fd     *os.File
	done   chan struct{}
	once   sync.Once
	result TetherProbeTapResult
}

// Open a narrow per-interface witness of IPv4 echo requests to the
// known endpoint. The kernel returns only the fixed IPv4 header;
// no MAC, transport identity, application payload or ICMP data.
func StartTetherProbeTap(index int, prefix netip.Prefix) (*TetherProbeTap, error) {
	if index <= 0 || !prefix.IsValid() || !prefix.Addr().Is4() {
		return nil, errors.New("invalid diagnostic tether tap scope")
	}
	fd, e := unix.Socket(unix.AF_PACKET, unix.SOCK_DGRAM|unix.SOCK_CLOEXEC|unix.SOCK_NONBLOCK, 0)
	if e != nil {
		return nil, e
	}
	fail := func(e error) (*TetherProbeTap, error) { _ = unix.Close(fd); return nil, e }
	key := netip.MustParseAddr(TetherPathProbeIPv4).As4()
	filter := []unix.SockFilter{
		{Code: 0x30, K: 0}, // IP version / header length
		{Code: 0x54, K: 0xf0},
		{Code: 0x15, K: 0x40, Jf: 7},
		{Code: 0x30, K: 9},
		{Code: 0x15, K: unix.IPPROTO_ICMP, Jf: 5},
		{Code: 0x20, K: 16},
		{Code: 0x15, K: binary.BigEndian.Uint32(key[:]), Jf: 3},
		{Code: 0xb1, K: 0}, // dynamic IHL
		{Code: 0x50, K: 0},
		{Code: 0x15, K: 8, Jt: 1}, // ICMP echo request only
		{Code: 0x06},
		{Code: 0x06, K: 20},
	}
	if e = unix.SetsockoptSockFprog(fd, unix.SOL_SOCKET, unix.SO_ATTACH_FILTER, &unix.SockFprog{Len: uint16(len(filter)), Filter: &filter[0]}); e != nil {
		return fail(e)
	}
	// Without this kernel filter an outgoing duplicate could look like ingress.
	if e = unix.SetsockoptInt(fd, unix.SOL_PACKET, unix.PACKET_IGNORE_OUTGOING, 1); e != nil {
		return fail(e)
	}
	var raw [2]byte
	binary.BigEndian.PutUint16(raw[:], unix.ETH_P_ALL)
	if e = unix.Bind(fd, &unix.SockaddrLinklayer{Ifindex: index, Protocol: binary.NativeEndian.Uint16(raw[:])}); e != nil {
		return fail(e)
	}
	t := &TetherProbeTap{fd: os.NewFile(uintptr(fd), "wbd-private-tether-witness"), done: make(chan struct{})}
	go func() {
		defer close(t.done)
		var header [20]byte
		for {
			n, e := t.fd.Read(header[:])
			if e != nil {
				return
			}
			if n != len(header) {
				continue
			}
			src := netip.AddrFrom4([4]byte(header[12:16]))
			t.result.Received = true
			if prefix.Contains(src) {
				t.result.Last = src
			} else {
				t.result.OtherSource = true
			}
		}
	}()
	return t, nil
}

func (t *TetherProbeTap) Stop() TetherProbeTapResult {
	if t == nil {
		return TetherProbeTapResult{}
	}
	t.once.Do(func() { _ = t.fd.Close(); <-t.done })
	return t.result
}
