package faketcp

import (
	"encoding/binary"
	"errors"
	"net"
	"net/netip"
)

const (
	FlagFIN = 0x01
	FlagSYN = 0x02
	FlagRST = 0x04
	FlagPSH = 0x08
	FlagACK = 0x10

	DefaultWindowScale = 8
	DefaultIPv4PeerMSS = 536
	DefaultIPv6PeerMSS = 1220
	MaxWindowScale     = 14

	synOptionLen = 12
	MaxSACKBlocks = 4
)

var (
	ErrShortPacket  = errors.New("faketcp: short packet")
	ErrNotIPv4TCP   = errors.New("faketcp: not ipv4/tcp")
	ErrNotIPv6TCP   = errors.New("faketcp: not ipv6/tcp")
	ErrBadTCPHeader = errors.New("faketcp: invalid tcp header")
)

type SACKBlock struct {
	Start uint32
	End   uint32
}

// Segment is the shared TCP-compatible packet view. SYN negotiation fields are
// retained across bootstrap; negotiated RFC 2018 SACK blocks are used only by
// the detached steady recovery owner.
type Segment struct {
	SrcIP          [4]byte
	DstIP          [4]byte
	// Native IPv6 endpoints are never truncated into an IPv4 alias.
	SrcIP6         [16]byte
	DstIP6         [16]byte
	SrcPort        uint16
	DstPort        uint16
	Seq            uint32
	Ack            uint32
	Flags          uint8
	Window         uint16
	MSS            uint16
	MSSSet         bool
	SACKPermitted  bool
	WindowScale    uint8
	WindowScaleSet bool
	SACK           [MaxSACKBlocks]SACKBlock
	SACKN          int
	// Original cold SYN TCP option order is captured once for per-session
	// native receive presentation AFTER original Go credential TLS.
	// It grants no admission, route, lease, key, or DATA authorization.
	OriginalSYNPersona PacketPersona
	OriginalSYNPersonaKnown bool
	Payload        []byte
}

// IsIPv6 identifies the explicit native outer tuple. An IPv4 Segment retains
// its existing zero-valued IPv6 fields.
func (s Segment) IsIPv6() bool {
    return s.SrcIP6 != ([16]byte{}) || s.DstIP6 != ([16]byte{})
}
func nativeIPv6Unicast(ip [16]byte) bool {
    a := netip.AddrFrom16(ip)
    return !a.IsUnspecified() && !a.IsMulticast() && !a.Is4In6()
}
func (s Segment) validIPv6Tuple() bool {
    return s.SrcIP == ([4]byte{}) && s.DstIP == ([4]byte{}) &&
        nativeIPv6Unicast(s.SrcIP6) && nativeIPv6Unicast(s.DstIP6)
}
// Preserve the real transport address seen by crypto/tls and admission.
func nativeTCPIP(ip4 [4]byte, ip6 [16]byte) net.IP {
    if ip6 != ([16]byte{}) { return net.IP(ip6[:]) }
    return net.IPv4(ip4[0], ip4[1], ip4[2], ip4[3])
}
func defaultOuterPeerMSS(ipv6 bool) uint16 {
    if ipv6 { return DefaultIPv6PeerMSS }
    return DefaultIPv4PeerMSS
}

// IsInitialSYN accepts a normal initial TCP SYN independently of the WBD client
// presentation. ECE/CWR bits are intentionally tolerated; ACK/FIN/RST/PSH,
// SYN payload, invalid option values, or zero ports are not.
func IsInitialSYN(s Segment) bool {
	if s.IsIPv6() && !s.validIPv6Tuple() { return false }
	if s.Flags&FlagSYN == 0 ||
		s.Flags&(FlagACK|FlagFIN|FlagRST|FlagPSH) != 0 ||
		len(s.Payload) != 0 ||
		s.SrcPort == 0 || s.DstPort == 0 {
		return false
	}
	if s.MSSSet && s.MSS == 0 {
		return false
	}
	if s.WindowScaleSet && s.WindowScale > MaxWindowScale {
		return false
	}
	return true
}

// IsWBDHandshakeSegment recognizes the client presentation currently emitted by
// WBD. It is an appearance helper only and is deliberately NOT a server
// admission predicate; identity is decided later from the protected TLS path.
func IsWBDHandshakeSegment(s Segment) bool {
	return IsInitialSYN(s) &&
		s.MSSSet && s.MSS >= 536 && s.MSS <= 1460 &&
		s.SACKPermitted && s.WindowScaleSet && s.WindowScale == DefaultWindowScale
}

func IPv4(ip net.IP) ([4]byte, bool) {
	var out [4]byte
	v := ip.To4()
	if v == nil {
		return out, false
	}
	copy(out[:], v)
	return out, true
}

func packetOptionLen(flags uint8) int {
	if flags&FlagSYN != 0 {
		return synOptionLen
	}
	return 0
}

func PacketLen(flags uint8, payloadLen int) int {
	return 40 + packetOptionLen(flags) + payloadLen
}

// SteadyIPv4HeaderLen is the actual IPv4 header emitted by MarshalSegment.
// The steady carrier does not add IPv4 options.
func SteadyIPv4HeaderLen() int { return 20 }

// SteadyDataTCPHeaderLen is the actual TCP header on payload-bearing steady
// records. SACK is deliberately ACK/control-only, so data records stay option-free.
func SteadyDataTCPHeaderLen() int { return 20 }

// SegmentTCPHeaderLen returns the exact TCP header MarshalSegment will emit for
// this segment/persona, including negotiated control options such as SACK.
func SegmentTCPHeaderLen(seg Segment, persona PacketPersona) int {
	var optionStorage [40]byte
	return 20 + len(segmentOptionsInto(seg, persona, optionStorage[:]))
}

// MarshalSegment serializes the options carried by Segment itself. This is
// needed for server SYN-ACK negotiation: SACK/window-scale are only offered
// when the peer offered them. The legacy MarshalIPv4TCP helpers below keep the
// current V4 client SYN presentation from the source-locked Rust cold budget.
func MarshalSegment(seg Segment, ipID uint16, persona PacketPersona) []byte {
	// SACK and SYN options are at most 36 bytes. Keep the short option
	// scratch local and copy it into the final owned wire packet; no
	// separately allocated options survive this call.
	var optionStorage [40]byte
	opts := segmentOptionsInto(seg, persona, optionStorage[:])
	if seg.IsIPv6() { return marshalIPv6TCPSegment(seg, opts, persona) }
	buf := make([]byte, 40+len(opts)+len(seg.Payload))
	return marshalIPv4TCPSegmentInto(buf, seg, opts, ipID, persona)
}

func MarshalIPv4TCP(srcIP, dstIP [4]byte, srcPort, dstPort uint16, seq, ack uint32, flags uint8, window uint16, payload []byte, ipID uint16) []byte {
	buf := make([]byte, PacketLen(flags, len(payload)))
	return MarshalIPv4TCPPersonaInto(buf, srcIP, dstIP, srcPort, dstPort, seq, ack, flags, window, payload, ipID, DefaultPacketPersona)
}

func MarshalIPv4TCPPersonaInto(buf []byte, srcIP, dstIP [4]byte, srcPort, dstPort uint16, seq, ack uint32, flags uint8, window uint16, payload []byte, ipID uint16, persona PacketPersona) []byte {
	pkt := marshalIPv4TCPBaseInto(buf, srcIP, dstIP, srcPort, dstPort, seq, ack, flags, window, payload, ipID)
	if persona != PacketPersonaWindows11 {
		return pkt
	}

	ip := pkt[:20]
	ip[8] = 128
	binary.BigEndian.PutUint16(ip[10:12], 0)
	binary.BigEndian.PutUint16(ip[10:12], checksum(ip))

	if flags&FlagSYN == 0 {
		return pkt
	}

	tcp := pkt[20:]
	o := tcp[20:32]
	clear(o)
	o[0], o[1] = 2, 4
	binary.BigEndian.PutUint16(o[2:4], PublicV4AdvertisedMSS())
	o[4] = 1
	o[5], o[6], o[7] = 3, 3, DefaultWindowScale
	o[8], o[9] = 1, 1
	o[10], o[11] = 4, 2
	binary.BigEndian.PutUint16(tcp[16:18], 0)
	binary.BigEndian.PutUint16(tcp[16:18], tcpChecksum(srcIP, dstIP, tcp))
	return pkt
}

func marshalIPv4TCPBaseInto(buf []byte, srcIP, dstIP [4]byte, srcPort, dstPort uint16, seq, ack uint32, flags uint8, window uint16, payload []byte, ipID uint16) []byte {
	optLen := packetOptionLen(flags)
	need := 40 + optLen + len(payload)
	if len(buf) < need {
		panic("faketcp: marshal buffer too small")
	}
	buf = buf[:need]
	clear(buf[:40+optLen])

	ip := buf[:20]
	ip[0] = 0x45
	binary.BigEndian.PutUint16(ip[2:4], uint16(len(buf)))
	binary.BigEndian.PutUint16(ip[4:6], ipID)
	binary.BigEndian.PutUint16(ip[6:8], 0x4000)
	ip[8] = 64
	ip[9] = 6
	copy(ip[12:16], srcIP[:])
	copy(ip[16:20], dstIP[:])
	binary.BigEndian.PutUint16(ip[10:12], checksum(ip))

	tcp := buf[20:]
	binary.BigEndian.PutUint16(tcp[0:2], srcPort)
	binary.BigEndian.PutUint16(tcp[2:4], dstPort)
	binary.BigEndian.PutUint32(tcp[4:8], seq)
	binary.BigEndian.PutUint32(tcp[8:12], ack)
	tcp[12] = byte((20 + optLen) / 4 << 4)
	tcp[13] = flags
	binary.BigEndian.PutUint16(tcp[14:16], window)

	if flags&FlagSYN != 0 {
		o := tcp[20:32]
		o[0], o[1] = 2, 4
		binary.BigEndian.PutUint16(o[2:4], PublicV4AdvertisedMSS())
		o[4], o[5] = 4, 2
		o[6] = 1
		o[7], o[8], o[9] = 3, 3, DefaultWindowScale
		o[10], o[11] = 1, 1
	}

	copy(tcp[20+optLen:], payload)
	binary.BigEndian.PutUint16(tcp[16:18], tcpChecksum(srcIP, dstIP, tcp))
	return buf
}

func marshalIPv4TCPSegmentInto(buf []byte, seg Segment, opts []byte, ipID uint16, persona PacketPersona) []byte {
	need := 40 + len(opts) + len(seg.Payload)
	if len(buf) < need {
		panic("faketcp: marshal buffer too small")
	}
	buf = buf[:need]
	clear(buf[:40+len(opts)])

	ip := buf[:20]
	ip[0] = 0x45
	binary.BigEndian.PutUint16(ip[2:4], uint16(len(buf)))
	binary.BigEndian.PutUint16(ip[4:6], ipID)
	binary.BigEndian.PutUint16(ip[6:8], 0x4000)
	if persona == PacketPersonaWindows11 {
		ip[8] = 128
	} else {
		ip[8] = 64
	}
	ip[9] = 6
	copy(ip[12:16], seg.SrcIP[:])
	copy(ip[16:20], seg.DstIP[:])
	binary.BigEndian.PutUint16(ip[10:12], checksum(ip))

	tcp := buf[20:]
	binary.BigEndian.PutUint16(tcp[0:2], seg.SrcPort)
	binary.BigEndian.PutUint16(tcp[2:4], seg.DstPort)
	binary.BigEndian.PutUint32(tcp[4:8], seg.Seq)
	binary.BigEndian.PutUint32(tcp[8:12], seg.Ack)
	tcp[12] = byte((20 + len(opts)) / 4 << 4)
	tcp[13] = seg.Flags
	binary.BigEndian.PutUint16(tcp[14:16], seg.Window)
	copy(tcp[20:20+len(opts)], opts)
	copy(tcp[20+len(opts):], seg.Payload)
	binary.BigEndian.PutUint16(tcp[16:18], tcpChecksum(seg.SrcIP, seg.DstIP, tcp))
	return buf
}

// segmentOptions preserves the historical ownership behavior for internal
// helpers/tests that need a separate options slice. The steady raw marshal
// instead uses caller-supplied stack scratch to avoid a second allocation.
func segmentOptions(seg Segment, persona PacketPersona) []byte {
	var storage [40]byte
	opts := segmentOptionsInto(seg, persona, storage[:])
	if len(opts) == 0 {
		return nil
	}
	return append([]byte(nil), opts...)
}

// segmentOptionsInto writes up to 36 option bytes into caller-owned scratch.
// It preserves the SYN persona order, negotiated MSS/SACK/WS and RFC2018
// SACK padding exactly. The caller never returns an alias to this scratch.
func segmentOptionsInto(seg Segment, persona PacketPersona, storage []byte) []byte {
	opts := storage[:0]
	if seg.Flags&FlagSYN != 0 {
		appendMSS := func() {
			if !seg.MSSSet {
				return
			}
			opts = append(opts, 2, 4, 0, 0)
			binary.BigEndian.PutUint16(opts[len(opts)-2:], seg.MSS)
		}
		appendSACK := func() {
			if seg.SACKPermitted {
				opts = append(opts, 4, 2)
			}
		}
		appendWS := func() {
			if seg.WindowScaleSet {
				opts = append(opts, 3, 3, seg.WindowScale)
			}
		}
		if persona == PacketPersonaWindows11 {
			appendMSS()
			if seg.WindowScaleSet {
				opts = append(opts, 1)
				appendWS()
			}
			if seg.SACKPermitted {
				opts = append(opts, 1, 1)
				appendSACK()
			}
		} else {
			appendMSS()
			appendSACK()
			appendWS()
		}
		for len(opts)%4 != 0 {
			opts = append(opts, 1)
		}
		return opts
	}
	if seg.Flags&FlagACK == 0 || seg.SACKN <= 0 {
		return nil
	}
	n := seg.SACKN
	if n > MaxSACKBlocks {
		n = MaxSACKBlocks
	}
	optionLen := 2 + 8*n
	paddedLen := (optionLen + 3) &^ 3
	opts = storage[:paddedLen]
	clear(opts)
	opts[0], opts[1] = 5, byte(optionLen)
	for i := 0; i < n; i++ {
		off := 2 + 8*i
		binary.BigEndian.PutUint32(opts[off:off+4], seg.SACK[i].Start)
		binary.BigEndian.PutUint32(opts[off+4:off+8], seg.SACK[i].End)
	}
	return opts
}

func ParseIPv4TCP(packet []byte) (Segment, error) {
	var s Segment
	if len(packet) < 40 {
		return s, ErrShortPacket
	}
	if packet[0]>>4 != 4 || packet[9] != 6 {
		return s, ErrNotIPv4TCP
	}
	ihl := int(packet[0]&0x0f) * 4
	if ihl < 20 || len(packet) < ihl+20 {
		return s, ErrShortPacket
	}
	total := int(binary.BigEndian.Uint16(packet[2:4]))
	if total == 0 || total > len(packet) {
		total = len(packet)
	}
	if total < ihl+20 {
		return s, ErrShortPacket
	}
	tcp := packet[ihl:total]
	doff := int(tcp[12]>>4) * 4
	if doff < 20 || doff > len(tcp) {
		return s, ErrBadTCPHeader
	}

	copy(s.SrcIP[:], packet[12:16])
	copy(s.DstIP[:], packet[16:20])
	parseTCPFields(tcp, doff, &s)
	return s, nil
}

// The cold SYN persona and TCP option grammar are identical on both families.
func parseTCPFields(tcp []byte, doff int, s *Segment) {
	s.SrcPort = binary.BigEndian.Uint16(tcp[0:2])
	s.DstPort = binary.BigEndian.Uint16(tcp[2:4])
	s.Seq = binary.BigEndian.Uint32(tcp[4:8])
	s.Ack = binary.BigEndian.Uint32(tcp[8:12])
	s.Flags = tcp[13]
	s.Window = binary.BigEndian.Uint16(tcp[14:16])
	opts:=tcp[20:doff]
	parseTCPOptions(opts, s)
	// Only the established ORIGINAL WBD client SYN layouts are recognized.
	// These ordinary TCP option bytes already exist on the wire. Unknown
	// peers retain the server's configured persona as a cold fallback.
	// This is not a pre-TLS identity or protected admission decision.
	if s.Flags==FlagSYN && len(opts)==12 &&
		opts[0]==2 && opts[1]==4 && s.MSSSet &&
		s.SACKPermitted && s.WindowScaleSet &&
		s.WindowScale==DefaultWindowScale {
		switch {
		case opts[4]==4 && opts[5]==2 &&
			opts[6]==3 && opts[7]==3 && opts[8]==DefaultWindowScale &&
			opts[9]==1 && opts[10]==1 && opts[11]==1:
			s.OriginalSYNPersona=PacketPersonaLegacy
			s.OriginalSYNPersonaKnown=true
		case opts[4]==1 && opts[5]==3 && opts[6]==3 &&
			opts[7]==DefaultWindowScale && opts[8]==1 &&
			opts[9]==1 && opts[10]==4 && opts[11]==2:
			s.OriginalSYNPersona=PacketPersonaWindows11
			s.OriginalSYNPersonaKnown=true
		}
	}
	s.Payload = tcp[doff:]
}

// Native IPv6 has no IP-ID, IPv4 header checksum or DF field. Its TCP
// checksum uses the complete IPv6 pseudo-header and unmodified TLS bytes.
// This is the cold emitter; the steady DATA owner uses Rust scatter/in-place.
func marshalIPv6TCPSegment(seg Segment, opts []byte, persona PacketPersona) []byte {
    n := 20+len(opts)+len(seg.Payload)
    if !seg.validIPv6Tuple() || n>65535 { return nil }
    buf := make([]byte,40+n)
    buf[0]=0x60
    binary.BigEndian.PutUint16(buf[4:6],uint16(n))
    buf[6]=6
    if persona==PacketPersonaWindows11 { buf[7]=128 } else { buf[7]=64 }
    copy(buf[8:24],seg.SrcIP6[:])
    copy(buf[24:40],seg.DstIP6[:])
    tcp:=buf[40:]
    binary.BigEndian.PutUint16(tcp[0:2],seg.SrcPort)
    binary.BigEndian.PutUint16(tcp[2:4],seg.DstPort)
    binary.BigEndian.PutUint32(tcp[4:8],seg.Seq)
    binary.BigEndian.PutUint32(tcp[8:12],seg.Ack)
    tcp[12]=byte((20+len(opts))/4<<4)
    tcp[13]=seg.Flags
    binary.BigEndian.PutUint16(tcp[14:16],seg.Window)
    copy(tcp[20:20+len(opts)],opts)
    copy(tcp[20+len(opts):],seg.Payload)
    binary.BigEndian.PutUint16(tcp[16:18],tcpChecksumIPv6(seg.SrcIP6,seg.DstIP6,tcp))
    return buf
}

func tcpPseudoIPv6(src,dst [16]byte,n int) uint32 {
    // The upper-layer length is 32 bits, even though we emit no jumbograms.
    sum:=uint32(n>>16)+uint32(n&0xffff)+6
    for _,ip:=range [2][16]byte{src,dst} {
        for i:=0;i<16;i+=2 { sum+=uint32(binary.BigEndian.Uint16(ip[i:i+2])) }
    }
    return sum
}

func tcpChecksumIPv6(src,dst [16]byte,tcp []byte) uint16 {
    sum:=tcpPseudoIPv6(src,dst,len(tcp))
    for len(tcp)>=2 { sum+=uint32(binary.BigEndian.Uint16(tcp[:2]));tcp=tcp[2:] }
    if len(tcp)!=0 { sum+=uint32(tcp[0])<<8 }
    return finishChecksum(sum)
}

func ParseIPv6TCP(packet []byte) (Segment,error) {
    return parseIPv6TCPReceived(packet,false)
}

// Only the raw reader can supply same-message CHECKSUM_PARTIAL metadata.
// With partial=true the packet must be exclusively owned until return.
func parseIPv6TCPReceived(packet []byte, partial bool) (Segment,error) {
    var s Segment
    if len(packet)<60 { return s,ErrShortPacket }
    if packet[0]>>4!=6 || packet[6]!=6 || packet[7]==0 { return s,ErrNotIPv6TCP }
    // No fragment or extension header is emitted by this native carrier.
    if int(binary.BigEndian.Uint16(packet[4:6]))!=len(packet)-40 { return s,ErrShortPacket }
    copy(s.SrcIP6[:],packet[8:24]);copy(s.DstIP6[:],packet[24:40])
    if !s.validIPv6Tuple() { return Segment{},ErrNotIPv6TCP }
    tcp:=packet[40:]
    doff:=int(tcp[12]>>4)*4
    if doff<20 || doff>len(tcp) { return Segment{},ErrBadTCPHeader }
    // Go cold TCP owns the actual original TLS bootstrap, before M4 AEAD.
    if partial && binary.BigEndian.Uint16(tcp[16:18]) == ^finishChecksum(tcpPseudoIPv6(s.SrcIP6,s.DstIP6,len(tcp))) {
        // The field already contributes the folded pseudo-header seed.
        // Finish once for subsequent strict readers of the owned bytes.
        binary.BigEndian.PutUint16(tcp[16:18],checksum(tcp))
    } else if tcpChecksumIPv6(s.SrcIP6,s.DstIP6,tcp)!=0 { return Segment{},ErrBadTCPHeader }
    parseTCPFields(tcp,doff,&s)
    return s,nil
}

// Select from the received L3 packet, not from the application traffic.
func ParseOuterTCP(packet []byte) (Segment,error) {
    if len(packet)!=0 && packet[0]>>4==6 { return ParseIPv6TCP(packet) }
    return ParseIPv4TCP(packet)
}

func parseTCPOptions(opts []byte, s *Segment) {
	for i := 0; i < len(opts); {
		kind := opts[i]
		if kind == 0 {
			return
		}
		if kind == 1 {
			i++
			continue
		}
		if i+2 > len(opts) {
			return
		}
		l := int(opts[i+1])
		if l < 2 || i+l > len(opts) {
			return
		}
		switch {
		case kind == 2 && l == 4:
			s.MSS = binary.BigEndian.Uint16(opts[i+2 : i+4])
			s.MSSSet = true
		case kind == 3 && l == 3:
			s.WindowScale = opts[i+2]
			s.WindowScaleSet = true
		case kind == 4 && l == 2:
			s.SACKPermitted = true
		case kind == 5 && l >= 10 && (l-2)%8 == 0:
			n := (l - 2) / 8
			if n > MaxSACKBlocks {
				n = MaxSACKBlocks
			}
			for j := 0; j < n; j++ {
				off := i + 2 + j*8
				s.SACK[j] = SACKBlock{
					Start: binary.BigEndian.Uint32(opts[off : off+4]),
					End:   binary.BigEndian.Uint32(opts[off+4 : off+8]),
				}
			}
			s.SACKN = n
		}
		i += l
	}
}

func checksum(b []byte) uint16 {
	var sum uint32
	for len(b) >= 2 {
		sum += uint32(binary.BigEndian.Uint16(b[:2]))
		b = b[2:]
	}
	if len(b) != 0 {
		sum += uint32(b[0]) << 8
	}
	return finishChecksum(sum)
}

func tcpChecksum(srcIP, dstIP [4]byte, tcp []byte) uint16 {
	var sum uint32
	sum += uint32(binary.BigEndian.Uint16(srcIP[0:2]))
	sum += uint32(binary.BigEndian.Uint16(srcIP[2:4]))
	sum += uint32(binary.BigEndian.Uint16(dstIP[0:2]))
	sum += uint32(binary.BigEndian.Uint16(dstIP[2:4]))
	sum += 6
	sum += uint32(len(tcp))
	b := tcp
	for len(b) >= 2 {
		sum += uint32(binary.BigEndian.Uint16(b[:2]))
		b = b[2:]
	}
	if len(b) != 0 {
		sum += uint32(b[0]) << 8
	}
	return finishChecksum(sum)
}

func finishChecksum(sum uint32) uint16 {
	for sum>>16 != 0 {
		sum = (sum & 0xffff) + (sum >> 16)
	}
	return ^uint16(sum)
}
