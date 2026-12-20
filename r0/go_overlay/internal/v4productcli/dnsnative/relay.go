package dnsnative

import (
	"context"
	"encoding/binary"
	"errors"
	"log"
	"net"
	"net/netip"
	"runtime"
	"sync"
	"time"
)

const maxRelayClients = 64
const maxRelayDatagrams = 32

type relayPacketIO struct {
	read  func(buf []byte) (int, netip.AddrPort, netip.Addr, error)
	write func(buf []byte, peer netip.AddrPort, from netip.Addr) (int, error)
	close func() error
}

// Relay is a single owner's private loopback port. The kernel must prevent
// unselected local UIDs from connecting before this port is made available.
// A translated, permitted local packet may retain a non-loopback source;
// source IP is not authorization.
type Relay struct {
	ctx        context.Context
	cancel     context.CancelFunc
	resolver   *Resolver
	tcp        *net.TCPListener
	udp        *net.UDPConn
	generation uint64
	addr       netip.AddrPort
	mu         sync.Mutex
	clients    map[*net.TCPConn]struct{}
	ioErr      error
	wg         sync.WaitGroup
	once       sync.Once
	done       chan struct{}
	closeErr   error
	observed   [3]sync.Once
	packetIO   *relayPacketIO
}

// Start binds TCP and UDP on one 127.0.0.1 port. Supply the exact nonzero
// local port for a pre-installed UID access guard. With no port, the kernel
// selects an ephemeral one (for isolated tests or an existing guard).
func Start(ctx context.Context, generation uint64, resolver *Resolver, localPort ...uint16) (*Relay, error) {
	return listen(ctx, generation, resolver, "127.0.0.1", "4", localPort...)
}

// StartIPv6 is a second loopback transport for the same IPv4-only resolver.
// The caller protects the exact listener port before exposing either socket.
func StartIPv6(ctx context.Context, generation uint64, resolver *Resolver, port uint16) (*Relay, error) {
	return listen(ctx, generation, resolver, "::1", "6", port)
}

func listen(ctx context.Context, generation uint64, resolver *Resolver, host, family string, localPort ...uint16) (*Relay, error) {
	if ctx == nil || generation == 0 || resolver == nil || resolver.cfg.Dial == nil || len(localPort) > 1 {
		return nil, ErrInvalid
	}
	if err := ctx.Err(); err != nil {
		return nil, err
	}
	var requested uint16
	if len(localPort) == 1 {
		requested = localPort[0]
		if requested == 0 {
			return nil, ErrInvalid
		}
	}
	addr := netip.AddrPortFrom(netip.MustParseAddr(host), requested)
	tcp, err := net.ListenTCP("tcp"+family, net.TCPAddrFromAddrPort(addr))
	if err != nil {
		return nil, err
	}
	port := tcp.Addr().(*net.TCPAddr).Port
	addr = netip.AddrPortFrom(addr.Addr(), uint16(port))
	udp, err := net.ListenUDP("udp"+family, net.UDPAddrFromAddrPort(addr))
	if err != nil {
		return nil, errors.Join(err, ignoreClosed(tcp.Close()))
	}
	return startRelay(ctx, generation, resolver, tcp, udp, addr, nil)
}

func startRelay(ctx context.Context, generation uint64, resolver *Resolver, tcp *net.TCPListener,
	udp *net.UDPConn, addr netip.AddrPort, packetIO *relayPacketIO) (*Relay, error) {
	if err := ctx.Err(); err != nil {
		var extra error
        if packetIO != nil && packetIO.close != nil { extra = packetIO.close() }
        return nil, errors.Join(err, ignoreClosed(tcp.Close()), ignoreClosed(udp.Close()), extra)
	}
	owner, cancel := context.WithCancel(ctx)
	r := &Relay{ctx: owner, cancel: cancel, resolver: resolver, tcp: tcp, udp: udp,
		generation: generation, addr: addr, clients: make(map[*net.TCPConn]struct{}),
		done: make(chan struct{}), packetIO: packetIO}
	r.wg.Add(2)
	go r.acceptTCP()
	go r.serveUDP()
	go func() { <-owner.Done(); _ = r.Close() }()
	return r, nil
}

func (r *Relay) Addr() netip.AddrPort  { return r.addr }
func (r *Relay) Port() uint16          { return r.addr.Port() }
func (r *Relay) Generation() uint64    { return r.generation }
func (r *Relay) Done() <-chan struct{} { return r.done }

func ignoreClosed(err error) error {
	if errors.Is(err, net.ErrClosed) {
		return nil
	}
	return err
}
func (r *Relay) abort(err error) {
	if r.ctx.Err() != nil {
		return
	}
	r.mu.Lock()
	if r.ioErr == nil {
		r.ioErr = err
	}
	r.mu.Unlock()
	r.cancel()
}
func (r *Relay) acceptTCP() {
	defer r.wg.Done()
	for {
		c, err := r.tcp.AcceptTCP()
		if err != nil {
			r.abort(err)
			return
		}
		r.mu.Lock()
		if r.ctx.Err() != nil || len(r.clients) >= maxRelayClients {
			r.mu.Unlock()
			_ = c.Close()
			continue
		}
		r.clients[c] = struct{}{}
		r.wg.Add(1)
		r.mu.Unlock()
		go r.serveTCP(c)
	}
}

// At most one event per outcome per listener. No names, addresses or payloads.
func (r *Relay) observe(q question, reply []byte) {
	if runtime.GOOS != "android" || len(reply) < 12 {
		return
	}
	idx := 0
	switch {
	case reply[3]&15 != 0:
		idx = 2
	case q.typ == 28 && binary.BigEndian.Uint16(reply[6:8]) == 0:
		idx = 1
	case q.typ != 1 || binary.BigEndian.Uint16(reply[6:8]) == 0:
		return
	}
	r.observed[idx].Do(func() {
		family := "4"
		if r.addr.Addr().Is6() {
			family = "6"
		}
		log.Printf("V4_PUBLIC_ANDROID_DNS%s_%s", family, [3]string{"A_REPLY", "AAAA_EMPTY", "ERROR_REPLY"}[idx])
	})
}
func (r *Relay) serveTCP(c *net.TCPConn) {
	defer r.wg.Done()
	defer func() {
		_ = c.Close()
		r.mu.Lock()
		delete(r.clients, c)
		r.mu.Unlock()
	}()
	for r.ctx.Err() == nil {
		if c.SetReadDeadline(time.Now().Add(30*time.Second)) != nil {
			return
		}
		query, err := readFrame(c, MaxQuery)
		if err != nil {
			return
		}
		q, err := parseQuery(query)
		if err != nil {
			return
		}
		reply, err := r.resolver.ResolveTCP(r.ctx, query)
		if r.ctx.Err() != nil {
			return
		}
		if err != nil {
			reply = failureReply(query, q)
		}
		if c.SetWriteDeadline(time.Now().Add(queryTimeout)) != nil {
			return
		}
		if writeFrame(c, reply) != nil {
			return
		}
		r.observe(q, reply)
	}
}
func (r *Relay) serveUDP() {
	defer r.wg.Done()
	slots := make(chan struct{}, maxRelayDatagrams)
	var scratch [MaxQuery + 1]byte
	for {
		var n int
		var peer netip.AddrPort
		var dst netip.Addr
		var err error
		if r.packetIO != nil {
			n, peer, dst, err = r.packetIO.read(scratch[:])
		} else {
			n, peer, err = r.udp.ReadFromUDPAddrPort(scratch[:])
		}
		if err != nil {
			r.abort(err)
			return
		}
		if n > MaxQuery || r.ctx.Err() != nil {
			continue
		}
		q, err := parseQuery(scratch[:n])
		if err != nil {
			continue
		}
		select {
		case slots <- struct{}{}:
		default:
			continue
		}
		query := append([]byte(nil), scratch[:n]...)
		r.wg.Add(1)
		go func() {
			defer r.wg.Done()
			defer func() { <-slots }()
			reply, err := r.resolver.Resolve(r.ctx, query)
			if r.ctx.Err() != nil {
				return
			}
			if err != nil {
				reply = failureReply(query, q)
			} else if len(reply) > udpReplyLimit(query, q) {
				// Do not return a partial RR. The local TCP owner handles retry.
				reply = questionReply(query, q, binary.BigEndian.Uint16(reply[2:4])|0x0200)
			}
			var sendErr error
			if r.packetIO != nil {
				_, sendErr = r.packetIO.write(reply, peer, dst)
			} else {
				_, sendErr = r.udp.WriteToUDPAddrPort(reply, peer)
			}
			if sendErr == nil {
				r.observe(q, reply)
			}
		}()
	}
}

func udpReplyLimit(query []byte, q question) int {
	if binary.BigEndian.Uint16(query[10:12]) == 1 {
		return min(MaxQuery, max(512, int(binary.BigEndian.Uint16(query[q.end+3:q.end+5]))))
	}
	return 512
}
func questionReply(query []byte, q question, flags uint16) []byte {
	out := append([]byte(nil), query[:q.end]...)
	binary.BigEndian.PutUint16(out[2:4], flags)
	clear(out[6:12]) // only qdcount=1; don't copy a partial RR
	return out
}
func failureReply(query []byte, q question) []byte {
	return questionReply(query, q, 0x8082|(binary.BigEndian.Uint16(query[2:4])&0x0110))
}

// Close cancels queries, closes both listeners and accepted TCP clients, and
// joins this exact owner's workers. Safe to call concurrently or after Done.
func (r *Relay) Close() error {
	if r == nil {
		return nil
	}
	r.once.Do(func() {
		r.cancel()
		err := errors.Join(ignoreClosed(r.tcp.Close()), ignoreClosed(r.udp.Close()))
		r.mu.Lock()
		for c := range r.clients {
			_ = c.Close()
		}
		r.mu.Unlock()
		r.wg.Wait()
        if r.packetIO != nil && r.packetIO.close != nil {
            err = errors.Join(err, r.packetIO.close())
        }
		r.mu.Lock()
		r.closeErr = errors.Join(err, r.ioErr)
		r.mu.Unlock()
		close(r.done)
	})
	return r.closeErr
}
