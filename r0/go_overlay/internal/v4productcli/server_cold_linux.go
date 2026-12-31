//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"context"
	"errors"
	"fmt"
	"log"
	"net"
	"net/netip"
	"sync"
	"time"

	"github.com/lly8666/wobuzhidao/internal/faketcp"
)

// This fan-in is for the original cold Go socket only. The authenticated
// Rust owners retain their exact receive tuples and never send DATA here.
type originalServerColdMux struct {
	ctx         context.Context
	stop        context.CancelFunc
	cfg         config
	ifindex     uint32
	persona     faketcp.PacketPersona
	mu          sync.RWMutex
	scopes      map[netip.Addr]*originalServerColdScope
	retired     map[netip.Addr]bool
	events      <-chan struct{}
	ingress     chan originalServerColdPacket
	readers     sync.WaitGroup
	watcherDone chan struct{}
	rescan      chan struct{}
	firstReady  chan struct{}
	readyOnce   sync.Once
	retry       bool
	closeOnce   sync.Once
	closeErr    error // first concrete cleanup error; never an accumulating Join chain
	closeFailures uint64
}

type originalServerColdScope struct {
	addr          netip.Addr
	raw           faketcp.ColdRawEndpoint
	undo          func() error
	accepting     bool
	dead          bool
	drainingSince time.Time
	detached      int
}

type originalServerColdPacket struct {
	scope   *originalServerColdScope
	segment faketcp.Segment
	wire    []byte
}

var errOriginalColdAddressGone = errors.New("original server cold address unavailable")

// Caller holds m.mu. A failed cleanup remains a final Stop error, but later
// successful retries must not wrap it again, nor may repeated failures retain
// an unbounded chain. The current failure is logged at each call site.
func (m *originalServerColdMux) noteCloseErrorLocked(err error) {
	if err == nil {
		return
	}
	if m.closeErr == nil {
		m.closeErr = err
	}
	if m.closeFailures != ^uint64(0) {
		m.closeFailures++
	}
}

func (m *originalServerColdMux) closeErrorLocked() error {
	if m.closeFailures > 1 {
		return fmt.Errorf("original server cold scope cleanup: %d failures, first: %w", m.closeFailures, m.closeErr)
	}
	return m.closeErr
}


func originalServerLocalFromFlow(f faketcp.ServerFlow) netip.Addr {
	if f.ServerIP6 != ([16]byte{}) {
		return netip.AddrFrom16(f.ServerIP6)
	}
	return netip.AddrFrom4(f.ServerIP)
}

func originalServerSegmentSource(s faketcp.Segment) netip.Addr {
	if s.IsIPv6() {
		return netip.AddrFrom16(s.SrcIP6)
	}
	return netip.AddrFrom4(s.SrcIP)
}

func openOriginalServerCold(ctx context.Context, c config, ifindex uint32, p faketcp.PacketPersona) (faketcp.ColdRawEndpoint, error) {
	if !c.serverAuto {
		return faketcp.OpenColdRawEndpoint(c.rawInterface, c.localIP, p, c.localPort)
	}
	ctx, stop := context.WithCancel(ctx)
	w, err := watchOriginalServerAddresses(ctx, ifindex)
	if err != nil {
		// An address inspection remains available if netlink notifications
		// cannot be subscribed; this is not a route or address bypass.
		log.Printf("V4_PUBLIC_SERVER_OUTER_ADDRESS_WATCH mode=rescan interface=%s error=%v", c.rawInterface, err)
	}
	m := &originalServerColdMux{ctx: ctx, stop: stop, cfg: c, ifindex: ifindex, persona: p,
		scopes: make(map[netip.Addr]*originalServerColdScope), retired: make(map[netip.Addr]bool),
		events: w, ingress: make(chan originalServerColdPacket, originalV4ColdAssociationSlots*2),
		watcherDone: make(chan struct{}), rescan: make(chan struct{}, 1), firstReady: make(chan struct{})}
	m.reconcile()
	go m.watch()
	return m, nil
}

func (m *originalServerColdMux) watch() {
	defer close(m.watcherDone)
	ticker := time.NewTicker(time.Second)
	defer ticker.Stop()
	for {
		select {
		case <-m.ctx.Done():
			// Subscriber owns only its own descriptor. Join it before the
			// endpoint lifecycle returns to the caller.
			if m.events != nil {
				for range m.events {
				}
			}
			return
		case _, ok := <-m.events:
			if !ok {
				m.events = nil
			}
			m.reconcile()
		case <-m.rescan:
			m.reconcile()
		case now := <-ticker.C:
			m.mu.RLock()
			needed := m.events == nil || m.retry
			for _, s := range m.scopes {
				if !s.accepting && s.detached == 0 && now.Sub(s.drainingSince) >= 45*time.Second {
					needed = true
					break
				}
			}
			m.mu.RUnlock()
			if needed {
				m.reconcile()
			}
		}
	}
}

func (m *originalServerColdMux) reconcile() {
	addrs, err := m.cfg.originalServerAddresses(m.ifindex)
	if err != nil {
		m.mu.Lock()
		m.retry = true
		m.mu.Unlock()
		return // transient dump failure is not proof the address disappeared
	}
	if m.ctx.Err() != nil {
		return
	}
	now := time.Now()
	valid := make(map[netip.Addr]bool, len(addrs))
	var candidates [2][]netip.Addr
	for _, a := range addrs {
		if _, ok := m.cfg.outerEndpointForAddress(a.addr); !ok {
			continue
		}
		valid[a.addr] = a.preferred
		if !a.preferred {
			continue
		}
		family := 0
		if a.addr.Is6() {
			family = 1
		}
		candidates[family] = append(candidates[family], a.addr)
	}
	m.mu.Lock()
	m.retry = false
	var closed []*originalServerColdScope
	for addr, scope := range m.scopes {
		_, exists := valid[addr]
		if !exists || scope.dead || (!scope.accepting && scope.detached == 0 && now.Sub(scope.drainingSince) >= 45*time.Second) {
			delete(m.scopes, addr)
			if !exists || scope.dead {
				m.retired[addr] = true
			}
			closed = append(closed, scope)
		}
	}
	for _, family := range candidates {
		var winner netip.Addr
		for _, a := range family {
			if m.retired[a] {
				continue
			}
			if s := m.scopes[a]; s != nil && s.accepting {
				winner = a
				break
			}
			if !winner.IsValid() || a.Compare(winner) < 0 {
				winner = a
			}
		}
		for addr, s := range m.scopes {
			// There is one preferred, new-admission socket per family;
			// an old valid local IPv6 may keep an authenticated owner.
			inFamily := false
			if len(family) > 0 {
				inFamily = addr.Is6() == family[0].Is6()
			}
			if s.accepting && ((!valid[addr]) || (inFamily && addr != winner)) {
				s.accepting = false
				s.drainingSince = now
				log.Printf("V4_PUBLIC_SERVER_OUTER_LISTENER_DRAIN family=%d interface=%s local_ip=%s port=%d",
					originalServerFamily(addr), m.cfg.rawInterface, addr, m.cfg.localPort)
			}
		}
		if !winner.IsValid() {
			continue
		}
		if s := m.scopes[winner]; s != nil {
			if !s.accepting {
				s.accepting = true
				m.logReady(winner)
			}
			continue
		}
		if len(m.scopes) >= originalV4NativeLaneSlots+4 {
			continue
		}
		m.mu.Unlock()
		undo, e := prepareManagedRST(m.cfg, winner)
		if e != nil {
			m.mu.Lock()
			m.retry = true
			log.Printf("V4_PUBLIC_SERVER_OUTER_LISTENER_PENDING family=%d interface=%s local_ip=%s reason=owned_rst error=%v",
				originalServerFamily(winner), m.cfg.rawInterface, winner, e)
			continue
		}
		raw, e := faketcp.OpenColdRawEndpoint(m.cfg.rawInterface, winner, m.persona, m.cfg.localPort)
		if e != nil {
			cleanup := undo()
			m.mu.Lock()
			m.retry = true
			m.noteCloseErrorLocked(cleanup)
			if cleanup != nil { log.Printf("V4_PUBLIC_SERVER_OUTER_LISTENER_CLEANUP_FAILED family=%d local_ip=%s error=%v", originalServerFamily(winner), winner, cleanup) }
			log.Printf("V4_PUBLIC_SERVER_OUTER_LISTENER_PENDING family=%d interface=%s local_ip=%s reason=cold_socket error=%v",
				originalServerFamily(winner), m.cfg.rawInterface, winner, e)
			continue
		}
		m.mu.Lock()
		s := &originalServerColdScope{addr: winner, raw: raw, undo: undo, accepting: true}
		m.scopes[winner] = s
		m.readers.Add(1)
		go m.readScope(s)
		m.logReady(winner)
	}
	m.mu.Unlock()
	for _, s := range closed {
		m.closeScope(s)
	}
}

func originalServerFamily(ip netip.Addr) int {
	if ip.Is6() {
		return 6
	}
	return 4
}
func (m *originalServerColdMux) logReady(addr netip.Addr) {
	m.readyOnce.Do(func() { close(m.firstReady) })
	log.Printf("V4_PUBLIC_SERVER_OUTER_LISTENER_READY family=%d interface=%s local_ip=%s port=%d",
		originalServerFamily(addr), m.cfg.rawInterface, addr, m.cfg.localPort)
}
func (m *originalServerColdMux) closeScope(s *originalServerColdScope) {
	err := errors.Join(s.raw.Close(), s.undo())
	if err != nil {
		m.mu.Lock()
		m.noteCloseErrorLocked(err)
		m.mu.Unlock()
		log.Printf("V4_PUBLIC_SERVER_OUTER_LISTENER_CLEANUP_FAILED family=%d local_ip=%s error=%v", originalServerFamily(s.addr), s.addr, err)
	}
	log.Printf("V4_PUBLIC_SERVER_OUTER_LISTENER_STOP family=%d interface=%s local_ip=%s port=%d result=%s",
		originalServerFamily(s.addr), m.cfg.rawInterface, s.addr, m.cfg.localPort,
		func() string {
			if err != nil {
				return "FAIL"
			}
			return "PASS"
		}())
}

func (m *originalServerColdMux) readScope(s *originalServerColdScope) {
	defer m.readers.Done()
	for {
		seg, wire, e := s.raw.ReadSegment()
		if e != nil {
			m.mu.Lock()
			if m.scopes[s.addr] == s {
				s.dead = true
			}
			m.mu.Unlock()
			select {
			case m.rescan <- struct{}{}:
			default:
			}
			return
		}
		select {
		case m.ingress <- originalServerColdPacket{s, seg, wire}:
		case <-m.ctx.Done():
			return
		}
	}
}

// The mux and admission loop derive sibling contexts from the signal
// context. The mux may wake its reader before the sibling is canceled.
func originalServerColdReadCanceled(parent context.Context, raw faketcp.ColdRawEndpoint, err error) bool {
	if err != net.ErrClosed || parent.Err() == nil {
		return false
	}
	_, ownedMux := raw.(*originalServerColdMux)
	return ownedMux
}

func (m *originalServerColdMux) ReadSegment() (faketcp.Segment, []byte, error) {
	for {
		select {
		case <-m.ctx.Done():
			return faketcp.Segment{}, nil, net.ErrClosed
		case p := <-m.ingress:
			m.mu.RLock()
			usable := m.scopes[p.scope.addr] == p.scope && !p.scope.dead &&
				(p.scope.accepting || !faketcp.IsInitialSYN(p.segment))
			m.mu.RUnlock()
			if usable {
				return p.segment, p.wire, nil
			}
		}
	}
}

func (m *originalServerColdMux) WriteSegment(s faketcp.Segment) ([]byte, error) {
	m.mu.RLock()
	defer m.mu.RUnlock()
	p := m.scopes[originalServerSegmentSource(s)]
	if p == nil || p.dead || s.SrcPort != m.cfg.localPort {
		return nil, errOriginalColdAddressGone
	}
	wire, err := p.raw.WriteSegment(s)
	if err != nil {
		return nil, fmt.Errorf("%w: %v", errOriginalColdAddressGone, err)
	}
	return wire, nil
}

// Existing code uses a single destination socket. Auto must take its
// detached filter from the original full server tuple, never a family-wide
// projection of peer ports across old and new addresses.
func (m *originalServerColdMux) ExcludeDetachedDataSet([]faketcp.DetachedPeer) error {
	return errors.New("dual outer filter requires original server tuples")
}
func (m *originalServerColdMux) RestoreOriginalBootstrapPortFilter() error {
	return m.updateDetached(nil, nil)
}
func (m *originalServerColdMux) updateDetached(
	active map[*faketcp.ServerAssociation]faketcp.DetachedPeer, extra []faketcp.ServerFlow,
) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	byLocal := make(map[netip.Addr][]faketcp.DetachedPeer)
	for a, p := range active {
		addr := originalServerLocalFromFlow(a.Flow())
		byLocal[addr] = append(byLocal[addr], p)
	}
	for _, f := range extra {
		addr := originalServerLocalFromFlow(f)
		s := m.scopes[addr]
		if s == nil || s.dead {
			return errOriginalColdAddressGone
		}
		byLocal[addr] = append(byLocal[addr], f.ClientEndpoint())
	}
	for addr, s := range m.scopes {
		if s.dead {
			continue
		}
		sub := byLocal[addr]
		var err error
		if len(sub) == 0 {
			if s.detached != 0 {
				err = s.raw.RestoreOriginalBootstrapPortFilter()
			}
		} else {
			err = s.raw.ExcludeDetachedDataSet(sub)
		}
		if err != nil {
			return err
		}
		s.detached = len(sub)
	}
	return nil
}

func updateOriginalServerDetached(raw faketcp.ColdRawEndpoint,
	active map[*faketcp.ServerAssociation]faketcp.DetachedPeer, extra ...faketcp.ServerFlow,
) error {
	if m, ok := raw.(*originalServerColdMux); ok {
		return m.updateDetached(active, extra)
	}
	peers := make([]faketcp.DetachedPeer, 0, len(active)+len(extra))
	for _, p := range active {
		peers = append(peers, p)
	}
	for _, f := range extra {
		peers = append(peers, f.ClientEndpoint())
	}
	if len(peers) == 0 {
		return raw.RestoreOriginalBootstrapPortFilter()
	}
	return raw.ExcludeDetachedDataSet(peers)
}

// Validate the immutable protected endpoint separately from a live address.
// At native handoff, updateOriginalServerDetached checks that same address
// and installs its filter under the mux lock, returning a scoped retirement
// error if the address disappeared after TLS rather than a fatal bad tuple.
func originalServerFlowConfigured(c config, f faketcp.ServerFlow) bool {
	if !c.serverAuto {
		return c.ownsServerEndpoint(f)
	}
	if f.ServerPort != c.localPort {
		return false
	}
	_, ok := c.outerEndpointForAddress(originalServerLocalFromFlow(f))
	return ok
}

func originalServerScopedConfig(c config, raw faketcp.ColdRawEndpoint, f faketcp.ServerFlow) (config, bool) {
	if f.ServerPort != c.localPort {
		return config{}, false
	}
	if m, ok := raw.(*originalServerColdMux); ok {
		addr := originalServerLocalFromFlow(f)
		if !m.isCurrent(addr) {
			return config{}, false
		}
		budget, ok := c.outerEndpointForAddress(addr)
		if !ok {
			return config{}, false
		}
		return c.withServerEndpoint(budget), true
	}
	return c, c.ownsServerEndpoint(f)
}

func (m *originalServerColdMux) isCurrent(addr netip.Addr) bool {
	m.mu.RLock()
	defer m.mu.RUnlock()
	s := m.scopes[addr]
	return s != nil && !s.dead
}

func originalServerFlowCurrent(raw faketcp.ColdRawEndpoint, f faketcp.ServerFlow) bool {
	if m, ok := raw.(*originalServerColdMux); ok {
		return m.isCurrent(originalServerLocalFromFlow(f))
	}
	return true
}

func (m *originalServerColdMux) retiredSnapshot() map[netip.Addr]bool {
	m.mu.RLock()
	defer m.mu.RUnlock()
	if len(m.retired) == 0 {
		return nil
	}
	out := make(map[netip.Addr]bool, len(m.retired))
	for a := range m.retired {
		out[a] = true
	}
	return out
}

func (m *originalServerColdMux) releaseRetired(addrs map[netip.Addr]bool) {
	m.mu.Lock()
	defer m.mu.Unlock()
	for a := range addrs {
		delete(m.retired, a)
	}
	select {
	case m.rescan <- struct{}{}:
	default:
	}
}

func (m *originalServerColdMux) Close() error {
	m.closeOnce.Do(func() {
		m.stop()
		<-m.watcherDone
		m.mu.Lock()
		snapshot := m.scopes
		m.scopes = nil
		m.mu.Unlock()
		for _, s := range snapshot {
			m.closeScope(s)
		}
		m.readers.Wait()
	})
	m.mu.RLock()
	defer m.mu.RUnlock()
	return m.closeErrorLocked()
}

func originalServerFlowOwned(c config, raw faketcp.ColdRawEndpoint, f faketcp.ServerFlow) bool {
	_, ok := originalServerScopedConfig(c, raw, f)
	return ok
}

func originalServerListenerAddresses(raw faketcp.ColdRawEndpoint) []netip.Addr {
	m, ok := raw.(*originalServerColdMux)
	if !ok {
		return nil
	}
	m.mu.RLock()
	defer m.mu.RUnlock()
	var addrs []netip.Addr
	for a, s := range m.scopes {
		if s.accepting && !s.dead {
			addrs = append(addrs, a)
		}
	}
	return addrs
}

func originalServerRetiredAddresses(raw faketcp.ColdRawEndpoint) map[netip.Addr]bool {
	if m, ok := raw.(*originalServerColdMux); ok {
		return m.retiredSnapshot()
	}
	return nil
}

func releaseOriginalServerRetired(raw faketcp.ColdRawEndpoint, t *faketcp.ServerAssociationTable, addrs map[netip.Addr]bool) {
	if len(addrs) == 0 {
		return
	}
	m := raw.(*originalServerColdMux)
	t.RemoveWhere(func(f faketcp.ServerFlow) bool { return addrs[originalServerLocalFromFlow(f)] })
	m.releaseRetired(addrs)
}
