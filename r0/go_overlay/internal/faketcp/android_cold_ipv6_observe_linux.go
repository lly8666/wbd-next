//go:build linux

package faketcp

import (
	"crypto/sha256"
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

	// Only rejected reads and cold SYN-ACK witnesses take this lock.
	rxMu                    sync.Mutex
	rxAttached, rxRecording bool
	rxRejects               ipv6ColdRejectCounts
}

type ipv6ColdCounts struct {
	tx, rx, synack, rst                                   uint32
	unreachable, tooBig, timeExceeded, parameter, dropped uint32
	witnesses                                             cold6Witnesses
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
	witnesses   cold6Witnesses
}

type cold6Witness struct {
	match, header        [8]byte
	seen, expected       uint16
	length, aux, verdict byte
}

// Favor distinct copies over identical SYN-ACK retransmissions. Always
// bound storage and keep only numbers/fingerprints, never headers or bodies.
type cold6Witnesses struct {
	n     int
	items [2]cold6Witness
}

func (w *cold6Witnesses) add(ip []byte, aux, verdict byte) {
	if w.n == len(w.items) || len(ip) < 60 || ip[53]&(FlagSYN|FlagACK|FlagRST) != FlagSYN|FlagACK {
		return
	}
	n := int(ip[52]>>4) * 4
	// The diagnostic never records a segment with data, even if the
	// matched packet carries SYN. It needs an intact, ordinary TCP header.
	if n < 20 || len(ip) < 40+n || int(binary.BigEndian.Uint16(ip[4:6])) != n {
		return
	}
	var matching [44]byte
	copy(matching[:32], ip[8:40])
	copy(matching[32:], ip[40:52])
	flowHash := sha256.Sum256(matching[:])
	var normalized [60]byte
	copy(normalized[:], ip[40:40+n])
	seen := binary.BigEndian.Uint16(normalized[16:18])
	normalized[16], normalized[17] = 0, 0
	headerHash := sha256.Sum256(normalized[:n])
	expected := tcpChecksumIPv6([16]byte(ip[8:24]), [16]byte(ip[24:40]), normalized[:n])
	if verdict == 0 {
		verdict = 'b'
		if tcpChecksumIPv6([16]byte(ip[8:24]), [16]byte(ip[24:40]), ip[40:40+n]) == 0 {
			verdict = 's'
		}
	}
	sample := cold6Witness{match: [8]byte(flowHash[:8]), header: [8]byte(headerHash[:8]),
		seen: seen, expected: expected, length: byte(n), aux: aux, verdict: verdict}
	for _, prior := range w.items[:w.n] {
		if prior == sample {
			return
		}
	}
	w.items[w.n] = sample
	w.n++
}

func (w cold6Witnesses) appendTo(b *strings.Builder) {
	if w.n == 0 {
		b.WriteByte('-')
	}
	for i, item := range w.items[:w.n] {
		if i != 0 {
			b.WriteByte(',')
		}
		fmt.Fprintf(b, "%x.%x.%04x.%04x.%d.%c.%c",
			item.match, item.header, item.seen, item.expected, item.length, item.aux, item.verdict)
	}
}

func cold6AncillaryStatus(control []byte, msgFlags int) byte {
	if msgFlags&unix.MSG_CTRUNC != 0 {
		return 't'
	}
	messages, err := unix.ParseSocketControlMessage(control)
	if err != nil {
		return 'u'
	}
	for _, m := range messages {
		if m.Header.Level != unix.SOL_PACKET || m.Header.Type != unix.PACKET_AUXDATA || len(m.Data) < 20 {
			continue
		}
		status := binary.NativeEndian.Uint32(m.Data[:4])
		switch status & (unix.TP_STATUS_CSUM_VALID | unix.TP_STATUS_CSUMNOTREADY) {
		case 0:
			return 'n'
		case unix.TP_STATUS_CSUM_VALID:
			return 'v'
		case unix.TP_STATUS_CSUMNOTREADY:
			return 'p'
		default:
			return 'x'
		}
	}
	return 'u'
}

// AttachIPv6ColdReceive watches parse results without changing admission.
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
	if !o.exactInbound(ip) {
		return
	}
	o.rxRejects.exact[k]++
	if ip[53]&(FlagSYN|FlagACK) == FlagSYN|FlagACK {
		o.rxRejects.exactSYNACK++
		verdict := byte('r')
		if k == cold6TCPChecksum {
			verdict = 'c'
		}
		o.rxRejects.witnesses.add(ip, 'u', verdict)
	}
}

// The reverse tuple is a correlation aid, not peer identity.
func (o *IPv6ColdObservation) exactInbound(ip []byte) bool {
	return len(ip) >= 54 && ip[0]>>4 == 6 && ip[6] == unix.IPPROTO_TCP &&
		[16]byte(ip[8:24]) == o.flow.PeerIP6 && [16]byte(ip[24:40]) == o.flow.LocalIP6 &&
		binary.BigEndian.Uint16(ip[40:42]) == o.flow.PeerPort &&
		binary.BigEndian.Uint16(ip[42:44]) == o.flow.LocalPort
}

func (o *IPv6ColdObservation) recordAcceptedSYNACK(ip []byte) {
	if !o.exactInbound(ip) {
		return
	}
	o.rxMu.Lock()
	defer o.rxMu.Unlock()
	if o.rxRecording {
		o.rxRejects.witnesses.add(ip, 'u', 'a')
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
	add := func(chain []coldIPv6Check, tail ...unix.SockFilter) {
		for i, c := range chain {
			ins = append(ins, unix.SockFilter{Code: unix.BPF_LD | c.width | unix.BPF_ABS, K: c.offset},
				unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JEQ | unix.BPF_K, K: c.value, Jf: uint8(2*(len(chain)-i-1) + len(tail))})
		}
		ins = append(ins, tail...)
	}
	ports := uint32(flow.LocalPort)<<16 | uint32(flow.PeerPort)
	reverse := uint32(flow.PeerPort)<<16 | uint32(flow.LocalPort)
	tcp := func(src, dst [16]byte, ports uint32) []coldIPv6Check {
		chain := []coldIPv6Check{{unix.BPF_B, 6, unix.IPPROTO_TCP}, word(40, ports)}
		return addr(addr(chain, 8, src), 24, dst)
	}
	tcpFlagsOnly := unix.SockFilter{Code: unix.BPF_RET | unix.BPF_K, K: 54}
	add(tcp(flow.LocalIP6, flow.PeerIP6, ports), tcpFlagsOnly)
	// Only match the complete TCP header for a candidate inbound SYN-ACK.
	// Copy exactly 40+TCP data offset, never any TCP payload.
	add(tcp(flow.PeerIP6, flow.LocalIP6, reverse),
		unix.SockFilter{Code: unix.BPF_LD | unix.BPF_B | unix.BPF_ABS, K: 53},
		unix.SockFilter{Code: unix.BPF_ALU | unix.BPF_AND | unix.BPF_K, K: FlagSYN | FlagACK | FlagRST},
		unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JEQ | unix.BPF_K, K: FlagSYN | FlagACK, Jf: 6},
		unix.SockFilter{Code: unix.BPF_LD | unix.BPF_B | unix.BPF_ABS, K: 52},
		unix.SockFilter{Code: unix.BPF_ALU | unix.BPF_AND | unix.BPF_K, K: 0xf0},
		unix.SockFilter{Code: unix.BPF_ALU | unix.BPF_RSH | unix.BPF_K, K: 2},
		unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JGE | unix.BPF_K, K: 20, Jf: 2},
		unix.SockFilter{Code: unix.BPF_ALU | unix.BPF_ADD | unix.BPF_K, K: 40},
		unix.SockFilter{Code: unix.BPF_RET | unix.BPF_A}, tcpFlagsOnly)
	// The attributable ICMPv6 quote stays limited to the tuple.
	chain := []coldIPv6Check{{unix.BPF_B, 6, unix.IPPROTO_ICMPV6}, {unix.BPF_B, 54, unix.IPPROTO_TCP}, word(88, ports)}
	add(addr(addr(addr(chain, 24, flow.LocalIP6), 56, flow.LocalIP6), 72, flow.PeerIP6),
		unix.SockFilter{Code: unix.BPF_RET | unix.BPF_K, K: 92})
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
	// Metadata only on the passive capture socket, never the actual receiver.
	_ = unix.SetsockoptInt(fd, unix.SOL_PACKET, unix.PACKET_AUXDATA, 1)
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
	var b [100]byte
	var control [128]byte
	for i := 0; i < 128; i++ {
		n, controlLen, msgFlags, sa, e := unix.Recvmsg(o.fd, b[:], control[:], unix.MSG_DONTWAIT)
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
					if c.witnesses.n < len(c.witnesses.items) && n <= len(b) && msgFlags&unix.MSG_TRUNC == 0 {
						c.witnesses.add(b[:n], cold6AncillaryStatus(control[:controlLen], msgFlags), 0)
					}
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

// Finish has no network effects. Only the tuple/sequence fingerprint,
// normalized header fingerprint and bounded checksum fields leave the tap.
// No address, packet bytes, payload or raw sequence values are written.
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
	extra.WriteString(" tap_w=")
	c.witnesses.appendTo(&extra)
	extra.WriteString(" go_w=")
	rejects.witnesses.appendTo(&extra)
	log.Printf("V4_PUBLIC_ANDROID_COLD6_SAMPLE role=client result=%s tap=%s ifindex=%d sport=%d elapsed_ms=%d send=%d accepted=%d dev_tx=%d dev_rx=%d synack=%d rst=%d unreachable=%d too_big=%d time_exceeded=%d param_problem=%d dropped=%d%s",
		result, o.tap, o.ifindex, o.flow.LocalPort, ms, o.sent.Load(), o.accepted.Load(),
		c.tx, c.rx, c.synack, c.rst, c.unreachable, c.tooBig, c.timeExceeded, c.parameter, c.dropped, extra.String())
}
