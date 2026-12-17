//go:build linux

package faketcp

import (
	"encoding/binary"
	"errors"
	"net"
	"net/netip"

	"golang.org/x/sys/unix"
)

// detachedDataKernelFilter starts with the existing receive-port filter. Before
// an authenticated ownership transfer, the original Go listener must see
// every TLS/bootstrap DATA packet. Afterwards ONLY payload-bearing packets
// from the detached four-tuple are excluded at socket ingress; new SYNs,
// pure ACK/FIN/RST, and other peers on the listening port remain visible.
// Both Normal and Game Rust M4 owners have independently opened exact-tuple
// raw receivers before this gate is armed.
func detachedDataKernelFilter(local [4]byte, port uint16, peer [4]byte, peerPort uint16) []unix.SockFilter {
	filters := rawReceivePortFilter(local, port)
	// Port-filter accept (instruction 14) continues to the tuple/data gate.
	// Its original reject at 15 remains the target of all earlier branches.
	filters[len(filters)-2] = unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JA, K: 1}
	acceptJumps := make([]int, 0, 4)
	appendCheck := func(ins unix.SockFilter, acceptOnFalse bool) {
		idx := len(filters)
		filters = append(filters, ins)
		if acceptOnFalse {
			acceptJumps = append(acceptJumps, idx)
		}
	}
	filters = append(filters, unix.SockFilter{Code: unix.BPF_LD | unix.BPF_W | unix.BPF_ABS, K: 26}) // IPv4 source
	appendCheck(unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JEQ | unix.BPF_K, K: binary.BigEndian.Uint32(peer[:])}, true)
	filters = append(filters,
		unix.SockFilter{Code: unix.BPF_LDX | unix.BPF_B | unix.BPF_MSH, K: 14}, // X = IP header bytes
		unix.SockFilter{Code: unix.BPF_LD | unix.BPF_H | unix.BPF_IND, K: 14},  // TCP source port
	)
	appendCheck(unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JEQ | unix.BPF_K, K: uint32(peerPort)}, true)
	filters = append(filters, unix.SockFilter{Code: unix.BPF_LD | unix.BPF_B | unix.BPF_IND, K: 27}) // TCP flags
	flagJump := len(filters)
	filters = append(filters, unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JSET | unix.BPF_K, K: 0x07}) // FIN|SYN|RST -> Go
	filters = append(filters,
		unix.SockFilter{Code: unix.BPF_LD | unix.BPF_H | unix.BPF_ABS, K: 16}, // IP total length
		unix.SockFilter{Code: unix.BPF_ST, K: 0},
		unix.SockFilter{Code: unix.BPF_LD | unix.BPF_B | unix.BPF_ABS, K: 14},
		unix.SockFilter{Code: unix.BPF_ALU | unix.BPF_AND | unix.BPF_K, K: 0x0f},
		unix.SockFilter{Code: unix.BPF_ALU | unix.BPF_LSH | unix.BPF_K, K: 2},
		unix.SockFilter{Code: unix.BPF_ST, K: 1}, // IP header bytes
		unix.SockFilter{Code: unix.BPF_LDX | unix.BPF_B | unix.BPF_MSH, K: 14},
		unix.SockFilter{Code: unix.BPF_LD | unix.BPF_B | unix.BPF_IND, K: 26}, // TCP data offset
		unix.SockFilter{Code: unix.BPF_ALU | unix.BPF_AND | unix.BPF_K, K: 0xf0},
		unix.SockFilter{Code: unix.BPF_ALU | unix.BPF_RSH | unix.BPF_K, K: 2},
		unix.SockFilter{Code: unix.BPF_MISC | unix.BPF_TAX}, // X = TCP header bytes
		unix.SockFilter{Code: unix.BPF_LD | unix.BPF_W | unix.BPF_MEM, K: 0},
		unix.SockFilter{Code: unix.BPF_ALU | unix.BPF_SUB | unix.BPF_X},
		unix.SockFilter{Code: unix.BPF_LDX | unix.BPF_W | unix.BPF_MEM, K: 1},
		unix.SockFilter{Code: unix.BPF_ALU | unix.BPF_SUB | unix.BPF_X},
	)
	zeroPayloadJump := len(filters)
	filters = append(filters,
		unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JEQ | unix.BPF_K, K: 0},
		unix.SockFilter{Code: unix.BPF_RET | unix.BPF_K, K: 0},          // detached DATA: drop before Go read/copy
		unix.SockFilter{Code: unix.BPF_RET | unix.BPF_K, K: ^uint32(0)}, // all other packets: preserve Go
	)
	accept := len(filters) - 1
	for _, idx := range acceptJumps {
		filters[idx].Jf = uint8(accept - idx - 1)
	}
	filters[flagJump].Jt = uint8(accept - flagJump - 1)
	filters[zeroPayloadJump].Jt = uint8(accept - zeroPayloadJump - 1)
	return filters
}

// ExcludeDetachedData is called only after the complete, authenticated
// Go->Rust Normal or Game M4 handoff reports success. Fail closed if the original listener
// has no exact kernel receive-port filter; never silently pay Go DATA CPU.
// The separate raw send FD is deliberately left open for control/cleanup.
func (e *RawIPv4Endpoint) ExcludeDetachedData(peerIP [4]byte, peerPort uint16) error {
	if e == nil {
		return errors.New("faketcp: nil detached original TLS endpoint")
	}
	e.mu.Lock()
	defer e.mu.Unlock()
	if e.closed {
		return net.ErrClosed
	}
	if !e.kernelPortFilter || e.receivePort == 0 || peerPort == 0 || peerIP == ([4]byte{}) {
		return errors.New("faketcp: detached original TLS requires exact kernel port and peer scope")
	}
	ins := detachedDataKernelFilter(e.localIP, e.receivePort, peerIP, peerPort)
	program := unix.SockFprog{Len: uint16(len(ins)), Filter: &ins[0]}
	return unix.SetsockoptSockFprog(e.recvFD, unix.SOL_SOCKET, unix.SO_ATTACH_FILTER, &program)
}


// QuiesceDetachedClientReceive retires the dedicated original Android IPv4
// Go receive socket after authenticated detach and successful native startup.
// Unlike a shared Linux listener it has no future peers, and its interface
// need not have an Ethernet-specific bootstrap port filter. Drop all packets
// only on this obsolete socket; the independent exact native receiver and
// the Go sender (including final verified bootstrap ACKs) are unchanged.
func (e *RawIPv4Endpoint) QuiesceDetachedClientReceive() error {
	if e == nil {
		return net.ErrClosed
	}
	e.mu.Lock()
	defer e.mu.Unlock()
	if e.closed || e.recvFD < 0 {
		return net.ErrClosed
	}
	instruction := [1]unix.SockFilter{{Code: unix.BPF_RET | unix.BPF_K, K: 0}}
	return unix.SetsockoptSockFprog(e.recvFD, unix.SOL_SOCKET, unix.SO_ATTACH_FILTER,
		&unix.SockFprog{Len: 1, Filter: &instruction[0]})
}

// Restore the ORIGINAL kernel bootstrap receive-port gate only after the
// LAST fully authenticated native Game group has drained. Keeping the final
// detached peer tuple in SO_ATTACH_FILTER would discard the NEW TLS payload
// when a mobile NAT legitimately reuses that same 4-tuple, despite its old
// Game M4 owner having stopped. Empty-group rearm must not be inferred from
// peer-supplied FIN/RST; the caller owns the exact native group Stop fence.
func (e *RawIPv4Endpoint) RestoreOriginalBootstrapPortFilter() error {
    if e==nil{return errors.New("faketcp: nil original TLS receive-port rearm")}
    e.mu.Lock()
    defer e.mu.Unlock()
    if e.closed{return net.ErrClosed}
    if !e.kernelPortFilter||e.receivePort==0{
        return errors.New("faketcp: no original kernel receive-port scope for rearm")
    }
    ins:=rawReceivePortFilter(e.localIP,e.receivePort)
    program:=unix.SockFprog{Len:uint16(len(ins)),Filter:&ins[0]}
    return unix.SetsockoptSockFprog(e.recvFD,unix.SOL_SOCKET,unix.SO_ATTACH_FILTER,&program)
}

// DetachedPeer is the inbound exact transport peer of a credential-checked
// original Go Game lane. All entries use one server IP and listening port.
// A same-source-IP NAT client is distinguished by its true TCP source port.
type DetachedPeer struct{
    IP [4]byte
    IP6 [16]byte
    Port uint16
}

// Unlike installing a new classic BPF program per lane (which overwrites the
// previous exclusion), compile up to 32 authenticated TCP tuples into ONE
// existing kernel listener filter: one Game2/4 lane group OR multiple
// independent protected-TLS device sessions. New SYN/control is still visible
// on the same port while native Rust owns their DATA.
func detachedDataKernelFilterSet(local [4]byte,port uint16,peers []DetachedPeer)([]unix.SockFilter,error){
    if port==0||len(peers)<1||len(peers)>32{return nil,errors.New("faketcp: expected 1..32 independently authenticated peers")}
    seen:=make(map[DetachedPeer]bool,len(peers))
    for _,peer:=range peers{
        if peer.Port==0||peer.IP==[4]byte{}||peer.IP6!=[16]byte{}||seen[peer]{
            return nil,errors.New("faketcp: invalid or repeated authenticated Game tuple")
        }
        seen[peer]=true
    }
    filter:=rawReceivePortFilter(local,port)
    // The port filter's success return is replaced by a branch over its
    // reject instruction into the exact peer tuple checks.
    filter[len(filter)-2]=unix.SockFilter{Code:unix.BPF_JMP|unix.BPF_JA,K:1}
    jumps:=make([]int,0,len(peers))
    for _,peer:=range peers{
        filter=append(filter,
            unix.SockFilter{Code:unix.BPF_LD|unix.BPF_W|unix.BPF_ABS,K:26},
            // Jf=4 skips source-port tests plus their branch on IP mismatch.
            unix.SockFilter{Code:unix.BPF_JMP|unix.BPF_JEQ|unix.BPF_K,Jf:4,K:binary.BigEndian.Uint32(peer.IP[:])},
            unix.SockFilter{Code:unix.BPF_LDX|unix.BPF_B|unix.BPF_MSH,K:14},
            unix.SockFilter{Code:unix.BPF_LD|unix.BPF_H|unix.BPF_IND,K:14},
            // Jf=1 skips the following jump when source port mismatches.
            unix.SockFilter{Code:unix.BPF_JMP|unix.BPF_JEQ|unix.BPF_K,Jf:1,K:uint32(peer.Port)},
        )
        jumps=append(jumps,len(filter))
        filter=append(filter,unix.SockFilter{Code:unix.BPF_JMP|unix.BPF_JA})
    }
    // New peer (including one using the same NAT IP) stays eligible for TLS.
    filter=append(filter,unix.SockFilter{Code:unix.BPF_RET|unix.BPF_K,K:^uint32(0)})
    common:=len(filter)
    // Reuse the already qualified IPv4/TCP header and DATA length gate.
    // No second parser, no per-packet Go loop, no wire changes.
    original:=detachedDataKernelFilter(local,port,peers[0].IP,peers[0].Port)
    filter=append(filter,original[len(rawReceivePortFilter(local,port))+5:]...)
    accept:=len(filter)-1
    for _,idx:=range jumps{
        filter[idx].K=uint32(common-idx-1)
    }
    for idx:=common;idx<len(filter);idx++{
        ins:=&filter[idx]
        if ins.Code==unix.BPF_JMP|unix.BPF_JSET|unix.BPF_K&&ins.K==0x07{
            ins.Jt=uint8(accept-idx-1)
        }
        if ins.Code==unix.BPF_JMP|unix.BPF_JEQ|unix.BPF_K&&
           ins.K==0&&idx+1<len(filter)&&
           filter[idx+1].Code==unix.BPF_RET|unix.BPF_K&&filter[idx+1].K==0{
            ins.Jt=uint8(accept-idx-1)
        }
    }
    return filter,nil
}

// Only after every original protected TLS lane has detached and one Rust
// GameAdapter has installed exact tuple M4 receivers. A single Linux packet
// filter handles all accepted lanes; repeated ExcludeDetachedData calls would
// accidentally re-expose earlier ciphertext to the Go hot path.
func (e *RawIPv4Endpoint) ExcludeDetachedDataSet(peers []DetachedPeer)error{
    if e==nil{return errors.New("faketcp: nil shared original TLS listener")}
    e.mu.Lock()
    defer e.mu.Unlock()
    if e.closed{return net.ErrClosed}
    if !e.kernelPortFilter||e.receivePort==0{
        return errors.New("faketcp: shared Game listener requires original receive-port filter")
    }
    ins,err:=detachedDataKernelFilterSet(e.localIP,e.receivePort,peers)
    if err!=nil{return err}
    program:=unix.SockFprog{Len:uint16(len(ins)),Filter:&ins[0]}
    return unix.SetsockoptSockFprog(e.recvFD,unix.SOL_SOCKET,unix.SO_ATTACH_FILTER,&program)
}


// RepeatDetachedBootstrapACK sends only the cumulative ACK for already
// verified TLS reply bytes. Original FakeTCP bootstrap Write waits for this
// ACK before the server may commit the native Rust M4 group. If the client's
// final ACK was lost after it detached, the server retransmits the TLS reply
// but the client's DATA RX filter correctly refuses that obsolete bootstrap
// payload. A bounded duplicate ACK from the exact old TCP flow restores
// that original outstanding ACK without re-entering Go DATA, opening a new
// connection, changing PN, or accepting untrusted bytes.
func (a *ClientAssociation) RepeatDetachedBootstrapACK()error{
    if a==nil{return ErrClientHandshake}
    a.mu.Lock()
    if a.state!=ClientAssociationDetached||a.bootstrap==nil{
        a.mu.Unlock()
        return ErrClientDetached
    }
    ack:=a.ackLocked()
    emit:=a.emit
    a.mu.Unlock()
    // No payload, no sequence advancement, no Rust owner or lease mutation.
    return emit(ack)
}

// ColdRawEndpoint is the original Linux TLS listener, never a steady DATA
// writer. An authenticated M4 transfer replaces the socket's kernel filter.
type ColdRawEndpoint interface {
	ReadSegment() (Segment, []byte, error)
	WriteSegment(Segment) ([]byte, error)
	ExcludeDetachedDataSet([]DetachedPeer) error
	RestoreOriginalBootstrapPortFilter() error
	Close() error
}

func (p DetachedPeer) Addr() netip.Addr {
	if p.IP6 != ([16]byte{}) {
		return netip.AddrFrom16(p.IP6)
	}
	return netip.AddrFrom4(p.IP)
}
func (f ServerFlow) ClientEndpoint() DetachedPeer {
	return DetachedPeer{IP: f.ClientIP, IP6: f.ClientIP6, Port: f.ClientPort}
}
func (f ClientFlow) PeerEndpoint() DetachedPeer {
	return DetachedPeer{IP: f.PeerIP, IP6: f.PeerIP6, Port: f.PeerPort}
}

// Only the pinned original AF_PACKET receive batch, locks and descriptors
// are shared. IPv6 has its own complete L3 header and AF_INET6 submission.
// Do not expose the original IPv4 WriteSegments method on the IPv6 socket.
type rawIPv6Endpoint struct {
	io    RawIPv4Endpoint
	local [16]byte
}

func OpenColdRawEndpoint(device string, local netip.Addr, persona PacketPersona, port uint16) (ColdRawEndpoint, error) {
	if port == 0 {
		return nil, errors.New("faketcp: exact cold receive port required")
	}
	if local.Is4() {
		return OpenRawIPv4EndpointWithOptions(device, local.As4(), persona, RawIPv4EndpointOptions{ReceivePort: port})
	}
	if local.Zone() != "" || !local.Is6() || !nativeIPv6Unicast(local.As16()) {
		return nil, errors.New("faketcp: invalid native IPv6 raw endpoint")
	}
	nic, err := net.InterfaceByName(device)
	if err != nil {
		return nil, err
	}
	if len(nic.HardwareAddr) != 6 && nic.Flags&net.FlagLoopback == 0 {
		return nil, errors.New("faketcp: IPv6 cold listener requires Ethernet framing")
	}
	addr := local.As16()
	// Protocol 0 prevents traffic entering before the filter and interface
	// are both installed. Bind below enables only IPv6 on the selected NIC.
	recv, err := unix.Socket(unix.AF_PACKET, unix.SOCK_RAW|unix.SOCK_CLOEXEC, 0)
	if err != nil {
		return nil, err
	}
	send := -1
	owned := false
	defer func() {
		if !owned {
			_ = unix.Close(recv)
			if send >= 0 {
				_ = unix.Close(send)
			}
		}
	}()
	buffer, err := configureRawReceiveBuffer(recv, 0)
	if err != nil {
		return nil, err
	}
	if err = unix.SetsockoptTimeval(recv, unix.SOL_SOCKET, unix.SO_RCVTIMEO, &unix.Timeval{Usec: 200000}); err != nil {
		return nil, err
	}
	_ = unix.SetsockoptInt(recv, unix.SOL_PACKET, unix.PACKET_IGNORE_OUTGOING, 1)
	if err = attachColdIPv6Filter(recv, addr, port, nil); err != nil {
		return nil, err
	}
	if err = unix.Bind(recv, &unix.SockaddrLinklayer{Ifindex: nic.Index, Protocol: rawHTONS(unix.ETH_P_IPV6)}); err != nil {
		return nil, err
	}
	send, err = unix.Socket(unix.AF_INET6, unix.SOCK_RAW|unix.SOCK_CLOEXEC, unix.IPPROTO_RAW)
	if err != nil {
		return nil, err
	}
	if err = unix.BindToDevice(send, device); err != nil {
		return nil, err
	}
	if err = unix.SetsockoptInt(send, unix.IPPROTO_IPV6, unix.IPV6_HDRINCL, 1); err != nil {
		return nil, err
	}
	if err = unix.Bind(send, &unix.SockaddrInet6{Addr: addr}); err != nil {
		return nil, err
	}
	owned = true
	return &rawIPv6Endpoint{local: addr, io: RawIPv4Endpoint{
		recvFD: recv, sendFD: send, persona: persona, receivePort: port, kernelPortFilter: true,
		receiveBuffer: buffer, recvBuf: make([]byte, 65536+64),
	}}, nil
}

// ConfigureOwnedColdTX applies the platform's selected Network only to this
// original cold sender before the first SYN.  The interface-index-owned packet
// receive socket and the frame construction remain unchanged.
func ConfigureOwnedColdTX(raw ColdRawEndpoint, configure func(int) error) error {
	var ep *RawIPv4Endpoint
	switch endpoint := raw.(type) {
	case *RawIPv4Endpoint:
		ep = endpoint
	case *rawIPv6Endpoint:
		ep = &endpoint.io
	default:
		return errors.New("faketcp: unknown native cold endpoint")
	}
	ep.mu.Lock()
	defer ep.mu.Unlock()
	if ep.closed || ep.sendFD < 0 || ep.recvFD < 0 {
		return net.ErrClosed
	}
	return configure(ep.sendFD)
}

func (e *rawIPv6Endpoint) WriteSegment(seg Segment) ([]byte, error) {
	s := &e.io
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.closed {
		return nil, net.ErrClosed
	}
	if seg.SrcIP6 != e.local || seg.SrcPort != s.receivePort || seg.DstPort == 0 || !seg.validIPv6Tuple() {
		return nil, ErrNotIPv6TCP
	}
	pkt := MarshalSegment(seg, 0, s.persona)
	if len(pkt) == 0 {
		return nil, ErrBadTCPHeader
	}
	// Linux raw IPv6 sin6_port is a protocol selector, NOT the TCP port.
	// Both TCP ports are already present in the checksummed header.
	dst := &unix.SockaddrInet6{Addr: seg.DstIP6}
	for {
		err := unix.Sendto(s.sendFD, pkt, 0, dst)
		if rawIOInterrupted(err) {
			continue
		}
		if err != nil {
			return nil, err
		}
		return pkt, nil
	}
}

func (e *rawIPv6Endpoint) ReadSegment() (Segment, []byte, error) {
	s := &e.io
	s.recvMu.Lock()
	defer s.recvMu.Unlock()
	for {
		s.mu.Lock()
		closed := s.closed
		s.mu.Unlock()
		if closed {
			return Segment{}, nil, net.ErrClosed
		}
		frame, outgoing, err := s.readRawFrame()
		if rawIOInterrupted(err) || errors.Is(err, unix.EAGAIN) {
			continue
		}
		if err != nil {
			return Segment{}, nil, err
		}
		if outgoing || len(frame) < 14+60 || binary.BigEndian.Uint16(frame[12:14]) != unix.ETH_P_IPV6 {
			continue
		}
		n := 40 + int(binary.BigEndian.Uint16(frame[18:20]))
		if n > len(frame)-14 {
			continue
		}
		ip := frame[14 : 14+n]
		seg, err := ParseIPv6TCP(ip)
		if err != nil || seg.DstIP6 != e.local || seg.DstPort != s.receivePort {
			continue
		}
		// The next recvmmsg reuses frame. Only the accepted bootstrap
		// packet crosses this ownership boundary, never Ethernet padding.
		owned := append([]byte(nil), ip...)
		seg.Payload = owned[n-len(seg.Payload):]
		return seg, owned, nil
	}
}

func (e *rawIPv6Endpoint) Close() error {
	s := &e.io
	s.mu.Lock()
	s.closed = true
	s.mu.Unlock()
	// SO_RCVTIMEO bounds this wait. Never recycle a descriptor underneath
	// the original reader, including a simultaneous Game generation change.
	s.recvMu.Lock()
	defer s.recvMu.Unlock()
	return s.Close()
}

func (e *rawIPv6Endpoint) ExcludeDetachedDataSet(peers []DetachedPeer) error {
	if len(peers) == 0 {
		return errors.New("faketcp: empty IPv6 detached set")
	}
	return e.installFilter(peers)
}
func (e *rawIPv6Endpoint) RestoreOriginalBootstrapPortFilter() error {
	return e.installFilter(nil)
}
func (e *rawIPv6Endpoint) installFilter(peers []DetachedPeer) error {
	s := &e.io
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.closed {
		return net.ErrClosed
	}
	return attachColdIPv6Filter(s.recvFD, e.local, s.receivePort, peers)
}
func attachColdIPv6Filter(fd int, local [16]byte, port uint16, peers []DetachedPeer) error {
	ins, err := coldIPv6KernelFilter(local, port, peers)
	if err != nil {
		return err
	}
	return unix.SetsockoptSockFprog(fd, unix.SOL_SOCKET, unix.SO_ATTACH_FILTER, &unix.SockFprog{Len: uint16(len(ins)), Filter: &ins[0]})
}

// One exact AF_PACKET Ethernet/IPv6/TCP listener. Before handoff (nil
// peers) all bootstrap payload is admitted. After handoff, drop only DATA
// matching a complete peer tuple. All conditional jumps stay within their
// local block even with 32 peers (classic BPF Jt/Jf are only eight bits).
func coldIPv6KernelFilter(local [16]byte, port uint16, peers []DetachedPeer) ([]unix.SockFilter, error) {
	if !nativeIPv6Unicast(local) || port == 0 || len(peers) > 32 {
		return nil, errors.New("faketcp: invalid IPv6 listener scope")
	}
	drop := unix.SockFilter{Code: unix.BPF_RET | unix.BPF_K}
	accept := unix.SockFilter{Code: unix.BPF_RET | unix.BPF_K, K: ^uint32(0)}
	ins := make([]unix.SockFilter, 0, 40+len(peers)*11)
	load := func(width uint16, offset uint32) {
		ins = append(ins, unix.SockFilter{Code: unix.BPF_LD | width | unix.BPF_ABS, K: offset})
	}
	require := func(value uint32) {
		ins = append(ins, unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JEQ | unix.BPF_K, K: value, Jt: 1}, drop)
	}
	load(unix.BPF_H, 12)
	require(unix.ETH_P_IPV6)
	load(unix.BPF_B, 14)
	ins = append(ins, unix.SockFilter{Code: unix.BPF_ALU | unix.BPF_AND | unix.BPF_K, K: 0xf0})
	require(0x60)
	load(unix.BPF_B, 20)
	require(unix.IPPROTO_TCP)
	for i := 0; i < 16; i += 4 {
		load(unix.BPF_W, uint32(38+i))
		require(binary.BigEndian.Uint32(local[i:]))
	}
	load(unix.BPF_H, 56)
	require(uint32(port))
	if len(peers) == 0 {
		return append(ins, accept), nil
	}
	load(unix.BPF_B, 67) // FIN, SYN or RST: keep control visible.
	ins = append(ins, unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JSET | unix.BPF_K, K: 7, Jf: 1}, accept)
	load(unix.BPF_B, 66)
	ins = append(ins,
		unix.SockFilter{Code: unix.BPF_ALU | unix.BPF_AND | unix.BPF_K, K: 0xf0},
		unix.SockFilter{Code: unix.BPF_ALU | unix.BPF_RSH | unix.BPF_K, K: 2},
		unix.SockFilter{Code: unix.BPF_MISC | unix.BPF_TAX})
	load(unix.BPF_H, 18) // IPv6 payload length > TCP header length, including options.
	ins = append(ins, unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JGT | unix.BPF_X, Jt: 1}, accept)
	seen := make(map[DetachedPeer]bool, len(peers))
	for _, peer := range peers {
		if peer.Port == 0 || peer.IP != ([4]byte{}) || !nativeIPv6Unicast(peer.IP6) || seen[peer] {
			return nil, errors.New("faketcp: invalid or duplicate detached IPv6 peer")
		}
		seen[peer] = true
		// Match source port first (Game lanes commonly share one IP).
		load(unix.BPF_H, 54)
		ins = append(ins, unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JEQ | unix.BPF_K, K: uint32(peer.Port), Jf: 9})
		for word := 0; word < 4; word++ {
			load(unix.BPF_W, uint32(22+4*word))
			ins = append(ins, unix.SockFilter{Code: unix.BPF_JMP | unix.BPF_JEQ | unix.BPF_K, K: binary.BigEndian.Uint32(peer.IP6[4*word:]), Jf: uint8(7 - 2*word)})
		}
		ins = append(ins, drop)
	}
	return append(ins, accept), nil
}
