package faketcp

import (
	"context"
	"errors"
	"net"
	"sync"
	"time"
)

const MaxSYNRetries = 5

var (
	ErrBadClientFlow   = errors.New("faketcp: invalid client flow")
	ErrClientHandshake = errors.New("faketcp: client handshake failed")
	ErrClientDetached  = errors.New("faketcp: client association detached")
)

type ClientFlow struct {
	LocalIP   [4]byte
	PeerIP    [4]byte
	LocalIP6  [16]byte
	PeerIP6   [16]byte
	LocalPort uint16
	PeerPort  uint16
}

func (f ClientFlow) IsIPv6() bool { return f.LocalIP6!=([16]byte{}) || f.PeerIP6!=([16]byte{}) }
func (f ClientFlow) Validate() error {
    if f.IsIPv6() {
        if f.LocalIP!=([4]byte{}) || f.PeerIP!=([4]byte{}) ||
            !nativeIPv6Unicast(f.LocalIP6) || !nativeIPv6Unicast(f.PeerIP6) ||
            f.LocalPort==0 || f.PeerPort==0 { return ErrBadClientFlow }
        return nil
    }
	if f.LocalIP == ([4]byte{}) || f.PeerIP == ([4]byte{}) ||
		f.LocalPort == 0 || f.PeerPort == 0 {
		return ErrBadClientFlow
	}
	return nil
}

func (f ClientFlow) MatchesInbound(seg Segment) bool {
	return seg.SrcIP == f.PeerIP && seg.DstIP == f.LocalIP &&
		seg.SrcIP6 == f.PeerIP6 && seg.DstIP6 == f.LocalIP6 &&
		seg.SrcPort == f.PeerPort && seg.DstPort == f.LocalPort
}

type ClientAssociationState uint8

const (
	ClientAssociationInit ClientAssociationState = iota
	ClientAssociationSYNSent
	ClientAssociationEstablished
	ClientAssociationDetached
	ClientAssociationClosed
)

type ClientHandoff struct {
	SendNext    uint32
	ReceiveNext uint32
	Peer         PeerTCPProfile

	AdvertisedWindow uint16
	WindowScale      uint8
	WindowScaleSet   bool
}

type ClientAssociation struct {
	mu sync.Mutex

	flow      ClientFlow
	state     ClientAssociationState
	clientISN uint32
	localMSS  uint16 // frozen on first SYN for every retry
	serverISN uint32
	peer      PeerTCPProfile

	sender    *Sender
	bootstrap *BootstrapStream
	emit      SegmentEmitter

	handshakeRTO time.Duration
	synSent      time.Time
	synRetries   uint32

	notify chan struct{}
}

func NewClientAssociation(flow ClientFlow, clientISN uint32, initialRTO time.Duration, emit SegmentEmitter) (*ClientAssociation, error) {
	if err := flow.Validate(); err != nil || emit == nil {
		return nil, ErrBadClientFlow
	}
	return &ClientAssociation{
		flow:         flow,
		state:        ClientAssociationInit,
		clientISN:    clientISN,
		localMSS:     publicOuterAdvertisedMSS(flow.IsIPv6()),
		sender:       NewSender(clientISN+1, initialRTO),
		emit:         emit,
		handshakeRTO: clampSenderRTO(initialRTO),
		notify:       make(chan struct{}, 1),
	}, nil
}

func (a *ClientAssociation) Flow() ClientFlow {
	a.mu.Lock()
	defer a.mu.Unlock()
	return a.flow
}

func (a *ClientAssociation) State() ClientAssociationState {
	a.mu.Lock()
	defer a.mu.Unlock()
	return a.state
}

func (a *ClientAssociation) PeerTCPProfile() PeerTCPProfile {
	a.mu.Lock()
	defer a.mu.Unlock()
	return a.peer
}

func (a *ClientAssociation) BootstrapConn() net.Conn {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.state != ClientAssociationEstablished || a.bootstrap == nil {
		return nil
	}
	return a.bootstrap
}

func (a *ClientAssociation) Start(now time.Time) error {
	a.mu.Lock()
	if a.state != ClientAssociationInit {
		a.mu.Unlock()
		return ErrClientHandshake
	}
	a.state = ClientAssociationSYNSent
	a.synSent = now
	seg := a.synLocked()
	emit := a.emit
	a.mu.Unlock()
	a.signal()
	return emit(seg)
}

func (a *ClientAssociation) WaitEstablished(ctx context.Context) error {
	if ctx == nil {
		return ErrClientHandshake
	}
	for {
		a.mu.Lock()
		state := a.state
		a.mu.Unlock()
		switch state {
		case ClientAssociationEstablished:
			return nil
		case ClientAssociationClosed:
			return ErrClientHandshake
		}
		select {
		case <-ctx.Done():
			return ctx.Err()
		case <-a.notify:
		}
	}
}

func (a *ClientAssociation) synLocked() Segment {
	return Segment{
		SrcIP: a.flow.LocalIP, DstIP: a.flow.PeerIP,
		SrcIP6: a.flow.LocalIP6, DstIP6: a.flow.PeerIP6,
		SrcPort: a.flow.LocalPort, DstPort: a.flow.PeerPort,
		Seq: a.clientISN, Flags: FlagSYN, Window: 65535,
		MSS: a.localMSS, MSSSet: true,
		SACKPermitted: true,
		WindowScale: DefaultWindowScale, WindowScaleSet: true,
	}
}

func (a *ClientAssociation) HandleSegment(seg Segment, now time.Time) error {
	if !a.flow.MatchesInbound(seg) {
		return ErrClientHandshake
	}

	a.mu.Lock()
	if a.state == ClientAssociationClosed {
		a.mu.Unlock()
		return ErrClientHandshake
	}
	// The reader can race Detach between its State check and this lock.
	// No late cold control, including RST, can close a detached owner.
	if a.state == ClientAssociationDetached {
		a.mu.Unlock()
		return ErrClientDetached
	}
	if seg.Flags&FlagRST != 0 {
		a.closeLocked(ErrBootstrapClosed)
		a.mu.Unlock()
		a.signal()
		return ErrClientHandshake
	}

	if a.state == ClientAssociationSYNSent {
		if seg.Flags&(FlagSYN|FlagACK) != FlagSYN|FlagACK ||
			seg.Flags&(FlagFIN|FlagRST|FlagPSH) != 0 ||
			len(seg.Payload) != 0 || seg.Ack != a.clientISN+1 {
			a.mu.Unlock()
			return ErrClientHandshake
		}
		peerMSS := defaultOuterPeerMSS(a.flow.IsIPv6())
		if seg.MSSSet {
			peerMSS = seg.MSS
		}
		a.serverISN = seg.Seq
		a.peer = PeerTCPProfile{
			AdvertisedMSS: seg.MSSSet,
			MSS: peerMSS,
			SACKPermitted: seg.SACKPermitted,
			WindowScale: seg.WindowScale,
			WindowScaleSet: seg.WindowScaleSet,
			InitialWindow: seg.Window,
		}
		a.sender.UpdatePeerWindow(seg.Window, seg.WindowScale, seg.WindowScaleSet)
		local := &net.TCPAddr{
			IP: nativeTCPIP(a.flow.LocalIP,a.flow.LocalIP6),
			Port: int(a.flow.LocalPort),
		}
		remote := &net.TCPAddr{
			IP: nativeTCPIP(a.flow.PeerIP,a.flow.PeerIP6),
			Port: int(a.flow.PeerPort),
		}
		stream, err := NewBootstrapStream(seg.Seq+1, a.sendBootstrap, a.sender.WaitAck, local, remote)
		if err != nil {
			a.closeLocked(err)
			a.mu.Unlock()
			a.signal()
			return err
		}
		if peerMSS < DefaultBootstrapChunk {
			stream.chunk = int(peerMSS)
		}
		stream.ConfigureWriteWindow(a.sender.WaitWindow, MaxBootstrapFlightChunks)
		a.bootstrap = stream
		a.state = ClientAssociationEstablished
		ack := a.ackLocked()
		emit := a.emit
		a.mu.Unlock()
		a.signal()
		return emit(ack)
	}

	if a.state != ClientAssociationEstablished || a.bootstrap == nil {
		a.mu.Unlock()
		return ErrClientHandshake
	}

	if seg.Flags&FlagSYN != 0 {
		if seg.Flags&FlagACK != 0 && seg.Ack == a.clientISN+1 && seg.Seq == a.serverISN {
			ack := a.ackLocked()
			emit := a.emit
			a.mu.Unlock()
			return emit(ack)
		}
		a.mu.Unlock()
		return ErrClientHandshake
	}

	if seg.Flags&FlagACK != 0 {
		a.sender.UpdatePeerWindow(seg.Window, a.peer.WindowScale, a.peer.WindowScaleSet)
		if err := a.sender.AckChecked(seg.Ack, now); err != nil {
			a.mu.Unlock()
			return err
		}
	}

	needACK := false
	if len(seg.Payload) != 0 {
		a.bootstrap.Feed(seg.Seq, seg.Payload)
		needACK = true
	}
	if seg.Flags&FlagFIN != 0 {
		a.bootstrap.FeedFIN(seg.Seq + uint32(len(seg.Payload)))
		needACK = true
	}
	if !needACK {
		a.mu.Unlock()
		return nil
	}
	ack := a.ackLocked()
	emit := a.emit
	a.mu.Unlock()
	return emit(ack)
}

func (a *ClientAssociation) sendBootstrap(payload []byte) (uint32, error) {
	now := time.Now()
	p := a.sender.Enqueue(payload, now)

	a.mu.Lock()
	if a.state != ClientAssociationEstablished || a.bootstrap == nil {
		a.mu.Unlock()
		return 0, ErrClientHandshake
	}
	ack := a.bootstrap.NextSeq()
	window := a.advertisedWindowLocked()
	flow := a.flow
	emit := a.emit
	a.mu.Unlock()

	err := emit(Segment{
		SrcIP: flow.LocalIP, DstIP: flow.PeerIP,
		SrcIP6: flow.LocalIP6, DstIP6: flow.PeerIP6,
		SrcPort: flow.LocalPort, DstPort: flow.PeerPort,
		Seq: p.Seq, Ack: ack, Flags: p.Flags, Window: window,
		Payload: p.Payload,
	})
	return p.End, err
}

func (a *ClientAssociation) ackLocked() Segment {
	return Segment{
		SrcIP: a.flow.LocalIP, DstIP: a.flow.PeerIP,
		SrcIP6: a.flow.LocalIP6, DstIP6: a.flow.PeerIP6,
		SrcPort: a.flow.LocalPort, DstPort: a.flow.PeerPort,
		Seq: a.sender.NextSeq(), Ack: a.bootstrap.NextSeq(),
		Flags: FlagACK, Window: a.advertisedWindowLocked(),
	}
}

func (a *ClientAssociation) advertisedWindowLocked() uint16 {
	if a.bootstrap == nil {
		return 65535
	}
	n := a.bootstrap.AvailableReceiveWindow()
	if n <= 0 {
		return 0
	}
	// The client SYN always offers DefaultWindowScale. A SYN-ACK WS option
	// means scaling was negotiated, so every post-handshake advertised window
	// must be encoded in that local scale just like the server side.
	if a.peer.WindowScaleSet {
		n >>= DefaultWindowScale
		if n == 0 {
			n = 1
		}
	}
	if n > 65535 {
		n = 65535
	}
	return uint16(n)
}

func (a *ClientAssociation) Detach() (ClientHandoff, error) {
	a.mu.Lock()
	if a.state != ClientAssociationEstablished || a.bootstrap == nil {
		a.mu.Unlock()
		return ClientHandoff{}, ErrClientHandshake
	}
	handoff := ClientHandoff{
		SendNext: a.sender.NextSeq(),
		ReceiveNext: a.bootstrap.NextSeq(),
		Peer: a.peer,
		AdvertisedWindow: steadyAdvertisedWindow(a.peer.WindowScaleSet),
		WindowScale: DefaultWindowScale,
		WindowScaleSet: a.peer.WindowScaleSet,
	}
	stream := a.bootstrap
	a.state = ClientAssociationDetached
	a.mu.Unlock()
	if err := stream.Detach(); err != nil {
		return ClientHandoff{}, err
	}
	a.signal()
	return handoff, nil
}

// RepeatGameColdFinalACK is shared by Normal and Game cold handoff.
// It sends only the frozen cumulative TLS ACK. A duplicate wholly below the
// original receive boundary is old bootstrap, never a new native record.
// A nil duplicate requests a repeat immediately after Detach.
func (a *ClientAssociation) RepeatGameColdFinalACK(duplicate *Segment) (bool,error) {
    a.mu.Lock()
    if a.state!=ClientAssociationDetached||a.bootstrap==nil{
        a.mu.Unlock()
        return false,nil
    }
    if duplicate!=nil&&(!a.flow.MatchesInbound(*duplicate)||len(duplicate.Payload)==0||
        duplicate.Flags&(FlagSYN|FlagFIN|FlagRST)!=0||
        int32(duplicate.Seq+uint32(len(duplicate.Payload))-a.bootstrap.NextSeq())>0){
        a.mu.Unlock()
        return false,nil
    }
    ack:=a.ackLocked()
    ack.Window=steadyAdvertisedWindow(a.peer.WindowScaleSet)
    emit:=a.emit
    a.mu.Unlock()
    return true,emit(ack)
}

func (a *ClientAssociation) EmitRetransmitDue(now time.Time) (bool, error) {
	a.mu.Lock()
	switch a.state {
	case ClientAssociationSYNSent:
		if a.synSent.IsZero() || now.Sub(a.synSent) < a.handshakeRTO {
			a.mu.Unlock()
			return false, nil
		}
		if a.synRetries >= MaxSYNRetries {
			a.closeLocked(ErrBootstrapTimeout)
			a.mu.Unlock()
			a.signal()
			return false, ErrBootstrapTimeout
		}
		a.synRetries++
		a.synSent = now
		seg := a.synLocked()
		emit := a.emit
		a.mu.Unlock()
		return true, emit(seg)
	case ClientAssociationEstablished:
		flow := a.flow
		ack := a.bootstrap.NextSeq()
		window := a.advertisedWindowLocked()
		emit := a.emit
		a.mu.Unlock()
		pending := a.sender.RetransmitDue(now)
		if pending == nil {
			return false, nil
		}
		return true, emit(Segment{
			SrcIP: flow.LocalIP, DstIP: flow.PeerIP,
		SrcIP6: flow.LocalIP6, DstIP6: flow.PeerIP6,
			SrcPort: flow.LocalPort, DstPort: flow.PeerPort,
			Seq: pending.Seq, Ack: ack,
			Flags: pending.Flags, Window: window,
			Payload: pending.Payload,
		})
	default:
		a.mu.Unlock()
		return false, nil
	}
}

func (a *ClientAssociation) closeLocked(err error) {
	if a.state == ClientAssociationClosed {
		return
	}
	a.state = ClientAssociationClosed
	if a.bootstrap != nil {
		a.bootstrap.Abort(err)
	}
	a.sender.Abort(err)
}

func (a *ClientAssociation) Close() {
	a.mu.Lock()
	a.closeLocked(ErrBootstrapClosed)
	a.mu.Unlock()
	a.signal()
}

func (a *ClientAssociation) signal() {
	select {
	case a.notify <- struct{}{}:
	default:
	}
}
