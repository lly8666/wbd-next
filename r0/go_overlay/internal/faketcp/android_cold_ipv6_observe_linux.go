//go:build linux

package faketcp

import (
	"encoding/binary"
	"errors"
	"fmt"
	"log"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"golang.org/x/sys/unix"
)

// IPv6ColdObservation is a passive, optional receipt for one client cold
// attempt. Its independent socket is read-only, bound to the selected
// device with a short header-only filter for just the current peer tuple.
// It neither consumes the product socket's packets nor sends any probes.
type IPv6ColdObservation struct {
	fd             int
	ifindex        uint32
	flow           ClientFlow
	start          time.Time
	tap            string
	sent, accepted atomic.Uint32

	// Only rejected reads take this lock. No additional work on accepted DATA.
	rxMu                    sync.Mutex
	rxAttached, rxRecording bool
	rxRejects               ipv6ColdRejectCounts
}

type ipv6ColdCounts struct {
	tx, rx, synack, rst                                   uint32
	unreachable, tooBig, timeExceeded, parameter, dropped uint32
}

type coldIPv6Reject uint8

const (
	cold6Frame coldIPv6Reject = iota
	cold6IPHeader
	cold6IPLength
	cold6TCPHeader
	cold6TCPChecksum
	cold6Local
	cold6Other
	cold6RejectCount
)

var cold6RejectLabels = [cold6RejectCount]string{
	"rx_frame", "rx_ip_header", "rx_ip_length", "rx_tcp_header",
	"rx_tcp_checksum", "rx_local", "rx_other",
}

type ipv6ColdRejectCounts struct {
	all, exact  [cold6RejectCount]uint32
	exactSYNACK uint32
}

// AttachIPv6ColdReceive observes the existing endpoint's rejection branches.
// The owner calls this before starting the sole cold read goroutine.
func (o *IPv6ColdObservation) AttachIPv6ColdReceive(raw ColdRawEndpoint) {
	e, ok := raw.(*rawIPv6Endpoint)
	if o == nil || !ok || e.local != o.flow.LocalIP6 || e.io.receivePort != o.flow.LocalPort {
		return
	}
	o.rxAttached, o.rxRecording = true, true
	e.coldObservation = o
}

func cold6RejectReason(ip []byte, err error) coldIPv6Reject {
	switch {
	case ip == nil:
		return cold6Frame
	case err == nil:
		return cold6Local
	case errors.Is(err, ErrShortPacket):
		return cold6IPLength
	case errors.Is(err, ErrNotIPv6TCP):
		return cold6IPHeader
	case errors.Is(err, ErrBadTCPHeader):
		// ParseIPv6TCP returns this value only for a bad data offset or
		// checksum. Classify its rejection without redoing the checksum
		// or changing what the parser (or caller) accepts.
		if len(ip) < 60 {
			return cold6IPLength
		}
		tcpLen := int(ip[52]>>4) * 4
		if tcpLen < 20 || tcpLen > len(ip)-40 {
			return cold6TCPHeader
		}
		return cold6TCPChecksum
	default:
		return cold6Other
	}
}

func (o *IPv6ColdObservation) recordReceiveReject(ip []byte, err error) {
	o.rxMu.Lock()
	defer o.rxMu.Unlock()
	if !o.rxRecording {
		return
	}
	k := cold6RejectReason(ip, err)
	o.rxRejects.all[k]++
	// The cold socket's filter checks local address/port only. These
	// counters require both addresses and both ports, but this is still
	// an unverified packet header, not evidence of server identity.
	if len(ip) < 54 || ip[0]>>4 != 6 || ip[6] != unix.IPPROTO_TCP ||
		[16]byte(ip[8:24]) != o.flow.PeerIP6 || [16]byte(ip[24:40]) != o.flow.LocalIP6 ||
		binary.BigEndian.Uint16(ip[40:42]) != o.flow.PeerPort ||
		binary.BigEndian.Uint16(ip[42:44]) != o.flow.LocalPort {
		return
	}
	o.rxRejects.exact[k]++
	if ip[53]&(FlagSYN|FlagACK) == FlagSYN|FlagACK {
		o.rxRejects.exactSYNACK++
	}
}

func (o *IPv6ColdObservation) finishReceive() (ipv6ColdRejectCounts, bool) {
	o.rxMu.Lock()
	defer o.rxMu.Unlock()
	o.rxRecording = false
	return o.rxRejects, o.rxAttached
}

type coldIPv6Check struct {
	width         uint16
	offset, value uint32
}

func androidColdIPv6ObserverFilter(flow ClientFlow) []unix.SockFilter {
	// Cooked packet sockets present the IP header at offset zero. The
	// observer deliberately labels counts as base-header-only; a frame
	// with extension headers is not evidence for either direction here.
	ins := []unix.SockFilter{
		{Code: unix.BPF_LD | unix.BPF_B | unix.BPF_ABS},
		{Code: unix.BPF_ALU | unix.BPF_AND | unix.BPF_K, K: 0xf0},
		{Code: unix.BPF_JMP | unix.BPF_JEQ | unix.BPF_K, K: 0x60, Jt: 1},
		{Code: unix.BPF_RET | unix.BPF_K},
	}
	word := func(offset, value uint32) coldIPv6Check { return coldIPv6Check{unix.BPF_W, offset, value} }
	addr := func(chain []coldIPv6Check, offset uint32, ip [16]byte) []coldIPv6Check {
		for i := uint32(0); i < 16; i += 4 {
			chain = append(chain, word(offset+i, binary.BigEndian.Uint32(ip[i:])))
		}
		return chain
	}
	add := func(chain []coldIPv6Check, bytes uint32) {
		for i, c := range chain {
			ins = append(ins, unix.SockFilter{Code: unix.BPF_LD | c.width | unix.BPF_ABS, K: c.offset},
				unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JEQ | unix.BPF_K, K: c.value, Jf: uint8(2*(len(chain)-i-1) + 1)})
		}
		ins = append(ins, unix.SockFilter{Code: unix.BPF_RET | unix.BPF_K, K: bytes})
	}
	ports := uint32(flow.LocalPort)<<16 | uint32(flow.PeerPort)
	reverse := uint32(flow.PeerPort)<<16 | uint32(flow.LocalPort)
	for _, c := range []struct {
		src, dst [16]byte
		ports    uint32
	}{
		{flow.LocalIP6, flow.PeerIP6, ports}, {flow.PeerIP6, flow.LocalIP6, reverse},
	} {
		chain := []coldIPv6Check{{unix.BPF_B, 6, unix.IPPROTO_TCP}, word(40, c.ports)}
		add(addr(addr(chain, 8, c.src), 24, c.dst), 54) // through TCP flags, never application data
	}
	// ICMPv6 from the network is attributable only if it quotes this
	// exact flow. Keep the quoted IP header and port numbers, not data.
	chain := []coldIPv6Check{{unix.BPF_B, 6, unix.IPPROTO_ICMPV6}, {unix.BPF_B, 54, unix.IPPROTO_TCP}, word(88, ports)}
	add(addr(addr(addr(chain, 24, flow.LocalIP6), 56, flow.LocalIP6), 72, flow.PeerIP6), 92)
	return append(ins, unix.SockFilter{Code: unix.BPF_RET | unix.BPF_K})
}

func StartIPv6ColdObservation(ifindex uint32, flow ClientFlow) *IPv6ColdObservation {
	o := &IPv6ColdObservation{fd: -1, ifindex: ifindex, flow: flow, start: time.Now(), tap: "unavailable"}
	if ifindex == 0 || !flow.IsIPv6() || flow.Validate() != nil {
		return o
	}
	// Protocol zero prevents any traffic until the narrow filter is
	// attached. ETH_P_ALL taps the kernel's local transmit-copy path.
	fd, e := unix.Socket(unix.AF_PACKET, unix.SOCK_DGRAM|unix.SOCK_NONBLOCK|unix.SOCK_CLOEXEC, 0)
	if e != nil {
		o.tap = "socket_error"
		return o
	}
	ins := androidColdIPv6ObserverFilter(flow)
	if e = unix.SetsockoptSockFprog(fd, unix.SOL_SOCKET, unix.SO_ATTACH_FILTER, &unix.SockFprog{Len: uint16(len(ins)), Filter: &ins[0]}); e != nil {
		_ = unix.Close(fd)
		o.tap = "filter_error"
		return o
	}
	if e = unix.Bind(fd, &unix.SockaddrLinklayer{Ifindex: int(ifindex), Protocol: rawHTONS(unix.ETH_P_ALL)}); e != nil {
		_ = unix.Close(fd)
		o.tap = "bind_error"
		return o
	}
	o.fd, o.tap = fd, "ready"
	return o
}

func (o *IPv6ColdObservation) ObserveEmitter(emit SegmentEmitter) SegmentEmitter {
	return func(s Segment) error {
		initial := s.Flags&(FlagSYN|FlagACK) == FlagSYN
		if initial {
			o.sent.Add(1)
		}
		err := emit(s)
		if initial && err == nil {
			o.accepted.Add(1)
		}
		return err
	}
}
func (o *IPv6ColdObservation) Close() {
	if o.fd >= 0 {
		_ = unix.Close(o.fd)
		o.fd = -1
	}
}

func (o *IPv6ColdObservation) collect() (c ipv6ColdCounts) {
	if o.fd < 0 {
		return c
	}
	defer o.Close()
	var b [92]byte
	for i := 0; i < 128; i++ {
		n, sa, e := unix.Recvfrom(o.fd, b[:], unix.MSG_DONTWAIT)
		if errors.Is(e, unix.EAGAIN) {
			break
		}
		if errors.Is(e, unix.EINTR) {
			continue
		}
		if e != nil {
			o.tap = "read_error"
			break
		}
		from, ok := sa.(*unix.SockaddrLinklayer)
		if !ok || uint32(from.Ifindex) != o.ifindex {
			continue
		}
		out := from.Pkttype == unix.PACKET_OUTGOING
		if n >= 54 && b[6] == unix.IPPROTO_TCP {
			sport := binary.BigEndian.Uint16(b[40:42])
			flags := b[53]
			if out && sport == o.flow.LocalPort && flags&(FlagSYN|FlagACK) == FlagSYN {
				c.tx++
			}
			if !out && sport == o.flow.PeerPort {
				c.rx++
				if flags&(FlagSYN|FlagACK) == FlagSYN|FlagACK {
					c.synack++
				}
				if flags&FlagRST != 0 {
					c.rst++
				}
			}
		} else if !out && n >= 92 && b[6] == unix.IPPROTO_ICMPV6 && b[48]>>4 == 6 {
			switch b[40] {
			case 1:
				c.unreachable++
			case 2:
				c.tooBig++
			case 3:
				c.timeExceeded++
			case 4:
				c.parameter++
			}
		}
		if i == 127 {
			o.tap = "limit"
		}
	}
	if stats, e := unix.GetsockoptTpacketStats(o.fd, unix.SOL_PACKET, unix.PACKET_STATISTICS); e == nil {
		c.dropped = stats.Drops
	} else if o.tap == "ready" {
		o.tap = "stats_unavailable"
	}
	return c
}

// Finish has no network effects. No address, packet bytes, payload, or
// sequence values are written. The local port plus the receipt timestamp
// distinguishes attempts in an operator's optional server-side counters.
func (o *IPv6ColdObservation) Finish(result string) {
	ms := time.Since(o.start).Milliseconds()
	rejects, attached := o.finishReceive()
	c := o.collect()
	var extra strings.Builder
	if attached {
		for k, label := range cold6RejectLabels {
			fmt.Fprintf(&extra, " %s=%d/%d", label, rejects.all[k], rejects.exact[k])
		}
		fmt.Fprintf(&extra, " rx_exact_reject_synack=%d", rejects.exactSYNACK)
	}
	log.Printf("V4_PUBLIC_ANDROID_COLD6_SAMPLE role=client result=%s tap=%s ifindex=%d sport=%d elapsed_ms=%d send=%d accepted=%d dev_tx=%d dev_rx=%d synack=%d rst=%d unreachable=%d too_big=%d time_exceeded=%d param_problem=%d dropped=%d%s",
		result, o.tap, o.ifindex, o.flow.LocalPort, ms, o.sent.Load(), o.accepted.Load(),
		c.tx, c.rx, c.synack, c.rst, c.unreachable, c.tooBig, c.timeExceeded, c.parameter, c.dropped, extra.String())
}
