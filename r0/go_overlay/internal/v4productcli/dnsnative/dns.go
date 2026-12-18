// Package dnsnative relays ordinary UDP and TCP DNS for an Android Root
// owner. It does not own routing, Android's system resolver, or the TUN.
// The owner must enforce local UID access and supply an explicitly bound
// physical or authenticated tunnel dialer. There is no default dialer.
package dnsnative

import (
	"context"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"net"
	"net/netip"
	"strings"
	"sync"
	"time"
)

type Path uint8

const (
	Physical Path = 1
	Tunnel   Path = 2
)

// Policy is fixed for the lifetime of one resolver generation.
type Policy uint8

const (
	PolicyTunnel Policy = iota + 1
	PolicyPhysical
	PolicyCNSplit
)

const (
	MaxQuery            = 4096
	MaxReply            = 16384
	maxCache            = 256
	maxFlight           = 64
	queryTimeout        = 3 * time.Second
	maxTunnelUDPPayload = 1232
	minDNSUDPPayload    = 512
)

var (
	ErrInvalid = errors.New("invalid ordinary DNS configuration or wire message")
	ErrBusy    = errors.New("ordinary DNS in-flight limit")
	ErrUnbound = errors.New("missing path-aware DNS dialer or CN rule matcher")
)

type DialFunc func(ctx context.Context, path Path, network, endpoint string) (net.Conn, error)
type CNMatch func(name string) bool

type Config struct {
	Policy   Policy
	Physical netip.AddrPort
	Tunnel   netip.AddrPort
	Match    CNMatch
	Dial     DialFunc
	// TunnelUDPMax is the active tunnel IPv4 UDP payload budget (TUN MTU
	// minus 28). Zero uses the conservative default. Physical DNS is unchanged.
	TunnelUDPMax int
	// IPv4Only is for the Android managed app resolver on its IPv4-only path.
	// Ordinary AAAA queries receive a local NOERROR/NODATA response.
	IPv4Only bool
}

// Resolver owns only per-generation wire handling, cache and upstream sockets.
type Resolver struct {
	cfg    Config
	mu     sync.Mutex
	cache  map[string]entry
	flying map[string]*flight
	active int // distinct cacheable and uncacheable operations together
}
type entry struct {
	wire      []byte
	at        time.Time
	until     time.Time
	ttlFields []int
}
type flight struct {
	done chan struct{}
	wire []byte
	err  error
}

func allowedEndpoint(ep netip.AddrPort) bool {
	ip := ep.Addr()
	return ep.IsValid() && ep.Port() != 0 && !ip.IsUnspecified() &&
		!ip.IsMulticast() && !ip.Is4In6() && ip.String() != "255.255.255.255"
}
func New(cfg Config) (*Resolver, error) {
	if cfg.Dial == nil {
		return nil, ErrUnbound
	}
	if cfg.TunnelUDPMax < 0 {
		return nil, ErrInvalid
	}
	if cfg.TunnelUDPMax == 0 || cfg.TunnelUDPMax > maxTunnelUDPPayload {
		cfg.TunnelUDPMax = maxTunnelUDPPayload
	}
	switch cfg.Policy {
	case PolicyTunnel:
		if !allowedEndpoint(cfg.Tunnel) {
			return nil, ErrInvalid
		}
	case PolicyPhysical:
		if !allowedEndpoint(cfg.Physical) {
			return nil, ErrInvalid
		}
	case PolicyCNSplit:
		if cfg.Match == nil {
			return nil, ErrUnbound
		}
		if !allowedEndpoint(cfg.Physical) || !allowedEndpoint(cfg.Tunnel) {
			return nil, ErrInvalid
		}
	default:
		return nil, ErrInvalid
	}
	return &Resolver{cfg: cfg, cache: make(map[string]entry), flying: make(map[string]*flight)}, nil
}
func (r *Resolver) decide(name string) (Path, string) {
	if r.cfg.Policy == PolicyPhysical || (r.cfg.Policy == PolicyCNSplit && r.cfg.Match(name)) {
		return Physical, r.cfg.Physical.String()
	}
	return Tunnel, r.cfg.Tunnel.String()
}
func isLabel(c byte) bool {
	return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
		(c >= '0' && c <= '9') || c == '-' || c == '_'
}
func readNameNoCompression(packet []byte, off int) (string, int, error) {
	if off < 12 || off >= len(packet) {
		return "", 0, ErrInvalid
	}
	var labels []string
	begin := off
	for steps := 0; steps < 128; steps++ {
		if off >= len(packet) {
			return "", 0, ErrInvalid
		}
		n := int(packet[off])
		off++
		if n == 0 {
			if off-begin > 255 {
				return "", 0, ErrInvalid
			}
			return strings.Join(labels, "."), off, nil
		}
		if n > 63 || off+n > len(packet) {
			return "", 0, ErrInvalid
		}
		for _, ch := range packet[off : off+n] {
			if !isLabel(ch) {
				return "", 0, ErrInvalid
			}
		}
		labels = append(labels, strings.ToLower(string(packet[off:off+n])))
		off += n
	}
	return "", 0, ErrInvalid
}

type question struct {
	name      string
	typ       uint16
	class     uint16
	end       int
	cacheable bool
}

func parseQuery(packet []byte) (question, error) {
	var q question
	if len(packet) < 17 || len(packet) > MaxQuery {
		return q, ErrInvalid
	}
	flags := binary.BigEndian.Uint16(packet[2:4])
	if flags&0x8000 != 0 || flags&0x7800 != 0 ||
		binary.BigEndian.Uint16(packet[4:6]) != 1 ||
		binary.BigEndian.Uint16(packet[6:8]) != 0 ||
		binary.BigEndian.Uint16(packet[8:10]) != 0 {
		return q, ErrInvalid
	}
	additional := binary.BigEndian.Uint16(packet[10:12])
	if additional > 1 {
		return q, ErrInvalid
	}
	name, off, err := readNameNoCompression(packet, 12)
	if err != nil || name == "" || len(name) > 253 || off+4 > len(packet) {
		return q, ErrInvalid
	}
	q = question{name: name, typ: binary.BigEndian.Uint16(packet[off : off+2]),
		class: binary.BigEndian.Uint16(packet[off+2 : off+4]), end: off + 4}
	if q.typ == 0 || q.class != 1 {
		return question{}, ErrInvalid
	}
	if additional == 0 && q.end != len(packet) {
		return question{}, ErrInvalid
	}
	if additional == 1 {
		// Only one bounded EDNS OPT RR; no concatenated hidden messages,
		// arbitrary additional records or malformed length fields.
		p := q.end
		if p+11 > len(packet) || packet[p] != 0 ||
			binary.BigEndian.Uint16(packet[p+1:p+3]) != 41 {
			return question{}, ErrInvalid
		}
		rdlen := int(binary.BigEndian.Uint16(packet[p+9 : p+11]))
		if p+11+rdlen != len(packet) {
			return question{}, ErrInvalid
		}
	}
	q.cacheable = additional == 0 && flags&0x0010 == 0 && flags&0x0020 == 0
	return q, nil
}
func ipv4OnlyAnswer(query []byte, q question) []byte {
	// QR and RA; echo RD/CD, but the local policy answer is neither AA nor AD.
	out := questionReply(query, q, 0x8080|(binary.BigEndian.Uint16(query[2:4])&0x0110))
	if binary.BigEndian.Uint16(query[10:12]) != 0 {
		var opt [11]byte
		binary.BigEndian.PutUint16(opt[1:3], 41)
		binary.BigEndian.PutUint16(opt[3:5], MaxQuery)
		if query[q.end+6] != 0 {
			opt[5] = 1 // BADVERS for an unsupported EDNS version; reply speaks EDNS(0).
		}
		opt[7] = query[q.end+7] & 0x80 // copy DO only, not arbitrary EDNS flags/options
		binary.BigEndian.PutUint16(out[10:12], 1)
		out = append(out, opt[:]...)
	}
	return out
}

func validateReply(query, reply []byte, q question) (bool, error) {
	if len(reply) < 12 || len(reply) > MaxReply || len(query) < 12 {
		return false, ErrInvalid
	}
	if reply[0] != query[0] || reply[1] != query[1] {
		return false, fmt.Errorf("%w: transaction ID mismatch", ErrInvalid)
	}
	flags := binary.BigEndian.Uint16(reply[2:4])
	if flags&0x8000 == 0 || flags&0x7800 != 0 ||
		binary.BigEndian.Uint16(reply[4:6]) != 1 {
		return false, ErrInvalid
	}
	name, off, err := readNameNoCompression(reply, 12)
	if err != nil || name != q.name || off+4 > len(reply) ||
		binary.BigEndian.Uint16(reply[off:off+2]) != q.typ ||
		binary.BigEndian.Uint16(reply[off+2:off+4]) != q.class {
		return false, fmt.Errorf("%w: answer question mismatches the original QNAME", ErrInvalid)
	}
	// A validated TC response need not include complete RRs.
	if flags&0x0200 != 0 {
		return true, nil
	}
	count := int(binary.BigEndian.Uint16(reply[6:8])) +
		int(binary.BigEndian.Uint16(reply[8:10])) +
		int(binary.BigEndian.Uint16(reply[10:12]))
	off += 4
	// Every RR needs at least a zero-length root name and its 10-byte header.
	if count > (len(reply)-off)/11 {
		return false, ErrInvalid
	}
	for i := 0; i < count; i++ {
		off, err = skipName(reply, off)
		if err != nil || off+10 > len(reply) {
			return false, ErrInvalid
		}
		off += 10 + int(binary.BigEndian.Uint16(reply[off+8:off+10]))
		if off > len(reply) {
			return false, ErrInvalid
		}
	}
	if off != len(reply) {
		return false, ErrInvalid
	}
	return false, nil
}
func skipName(message []byte, off int) (int, error) {
	if off < 0 || off >= len(message) {
		return 0, ErrInvalid
	}
	for steps := 0; steps < 128; steps++ {
		if off >= len(message) {
			return 0, ErrInvalid
		}
		n := message[off]
		if n == 0 {
			return off + 1, nil
		}
		if n&0xc0 == 0xc0 {
			if off+1 >= len(message) {
				return 0, ErrInvalid
			}
			ptr := int(n&0x3f)<<8 | int(message[off+1])
			if ptr >= off || ptr < 12 {
				return 0, ErrInvalid
			}
			return off + 2, nil
		}
		if n&0xc0 != 0 || n > 63 || off+1+int(n) > len(message) {
			return 0, ErrInvalid
		}
		off += 1 + int(n)
	}
	return 0, ErrInvalid
}
func cacheFields(reply []byte, q question) ([]int, uint32, bool) {
	flags := binary.BigEndian.Uint16(reply[2:4])
	if flags&0x0200 != 0 || flags&0x000f != 0 ||
		binary.BigEndian.Uint16(reply[4:6]) != 1 ||
		binary.BigEndian.Uint16(reply[8:10]) != 0 ||
		binary.BigEndian.Uint16(reply[10:12]) != 0 {
		return nil, 0, false
	}
	count := int(binary.BigEndian.Uint16(reply[6:8]))
	if count < 1 || count > 64 {
		return nil, 0, false
	}
	_, off, err := readNameNoCompression(reply, 12)
	if err != nil || off+4 > len(reply) {
		return nil, 0, false
	}
	off += 4
	var fields []int
	min := uint32(300)
	for i := 0; i < count; i++ {
		var e error
		off, e = skipName(reply, off)
		if e != nil || off+10 > len(reply) {
			return nil, 0, false
		}
		typ := binary.BigEndian.Uint16(reply[off : off+2])
		class := binary.BigEndian.Uint16(reply[off+2 : off+4])
		ttl := binary.BigEndian.Uint32(reply[off+4 : off+8])
		rdlen := int(binary.BigEndian.Uint16(reply[off+8 : off+10]))
		if class != q.class || typ == 41 || ttl == 0 || off+10+rdlen > len(reply) {
			return nil, 0, false
		}
		if ttl < min {
			min = ttl
		}
		fields = append(fields, off+4)
		off += 10 + rdlen
	}
	if off != len(reply) {
		return nil, 0, false
	}
	if min == 0 {
		return nil, 0, false
	}
	return fields, min, true
}
func withID(wire, query []byte) []byte {
	out := append([]byte(nil), wire...)
	copy(out[:2], query[:2])
	return out
}
func (r *Resolver) cached(key string, query []byte) ([]byte, bool) {
	e, ok := r.cache[key]
	if !ok {
		return nil, false
	}
	now := time.Now()
	if !now.Before(e.until) {
		delete(r.cache, key)
		return nil, false
	}
	out := withID(e.wire, query)
	elapsed := uint32(now.Sub(e.at) / time.Second)
	for _, off := range e.ttlFields {
		ttl := binary.BigEndian.Uint32(out[off : off+4])
		if elapsed >= ttl {
			ttl = 0
		} else {
			ttl -= elapsed
		}
		binary.BigEndian.PutUint32(out[off:off+4], ttl)
	}
	return out, true
}
func (r *Resolver) store(key string, reply []byte, q question) {
	offsets, ttl, ok := cacheFields(reply, q)
	if !ok {
		return
	}
	if len(r.cache) >= maxCache {
		for k, e := range r.cache {
			if !time.Now().Before(e.until) {
				delete(r.cache, k)
			}
		}
		if len(r.cache) >= maxCache {
			// Bounded even with 256 distinct live names; eviction does not
			// start a background timer or block DNS packet processing.
			for k := range r.cache {
				delete(r.cache, k)
				break
			}
		}
	}
	now := time.Now()
	r.cache[key] = entry{wire: append([]byte(nil), reply...), at: now,
		until:     now.Add(time.Duration(ttl) * time.Second),
		ttlFields: offsets}
}
func (r *Resolver) exchangeWire(ctx context.Context, path Path, network, address string, query []byte) ([]byte, error) {
	if err := ctx.Err(); err != nil {
		return nil, err
	}
	c, err := r.cfg.Dial(ctx, path, network, address)
	if err != nil {
		return nil, err
	}
	if c == nil {
		return nil, ErrUnbound
	}
	defer c.Close()
	end, _ := ctx.Deadline()
	if err = c.SetDeadline(end); err != nil {
		return nil, err
	}
	// One owner's Stop must not wait out an unrelated stalled DNS upstream.
	stop := context.AfterFunc(ctx, func() { _ = c.SetDeadline(time.Now()) })
	defer stop()
	if network == "udp" {
		n, err := c.Write(query)
		if err != nil {
			return nil, err
		}
		if n != len(query) {
			return nil, io.ErrShortWrite
		}
		var buf [MaxQuery + 1]byte
		n, err = c.Read(buf[:])
		if err != nil {
			return nil, err
		}
		if n > MaxQuery {
			return nil, ErrInvalid
		} // never return part of a datagram
		return append([]byte(nil), buf[:n]...), nil
	}
	if err = writeFrame(c, query); err != nil {
		return nil, err
	}
	return readFrame(c, MaxReply)
}

// boundTunnelEDNS changes only the OPT UDP payload size, never the client's
// original bytes, EDNS options, flags, question or transaction ID.
func boundTunnelEDNS(query []byte, q question, budget int) []byte {
	if binary.BigEndian.Uint16(query[10:12]) != 1 ||
		int(binary.BigEndian.Uint16(query[q.end+3:q.end+5])) <= budget {
		return query
	}
	bounded := append([]byte(nil), query...)
	binary.BigEndian.PutUint16(bounded[q.end+3:q.end+5], uint16(budget))
	return bounded
}

func (r *Resolver) exchange(ctx context.Context, query []byte, q question,
	path Path, address string, tcp bool) ([]byte, error) {
	ctx, cancel := context.WithTimeout(ctx, queryTimeout)
	defer cancel()
	// RFC 6891 treats advertised sizes below 512 as 512. If the actual
	// tunnel allows less than that, don't ask the peer for UDP at all.
	if !tcp && !(path == Tunnel && (r.cfg.TunnelUDPMax < minDNSUDPPayload || len(query) > r.cfg.TunnelUDPMax)) {
		udpQuery := query
		udpCtx, stopUDP := ctx, func() {}
		if path == Tunnel {
			udpQuery = boundTunnelEDNS(query, q, r.cfg.TunnelUDPMax)
			deadline, _ := ctx.Deadline()
			// Leave one third of the original budget for same-path TCP.
			udpCtx, stopUDP = context.WithTimeout(ctx, time.Until(deadline)*2/3)
		}
		reply, err := r.exchangeWire(udpCtx, path, "udp", address, udpQuery)
		stopUDP()
		if err == nil {
			truncated, err := validateReply(query, reply, q)
			if err != nil {
				return nil, err
			}
			if !truncated {
				// A valid response, including NXDOMAIN or SERVFAIL, is
				// not a network failure and must not trigger fallback.
				return reply, nil
			}
		} else {
			var timeout net.Error
			if path != Tunnel || ctx.Err() != nil ||
				(!errors.Is(err, context.DeadlineExceeded) &&
					(!errors.As(err, &timeout) || !timeout.Timeout())) {
				return nil, err
			}
		}
	}
	// TC or silent UDP loss: retry only on the exact configured upstream
	// and path, within the same owner context. TCP callers go straight here.
	reply, err := r.exchangeWire(ctx, path, "tcp", address, query)
	if err != nil {
		return nil, err
	}
	truncated, err := validateReply(query, reply, q)
	if err != nil {
		return nil, err
	}
	if truncated {
		return nil, ErrInvalid
	}
	return reply, nil
}

// Resolve sends one ordinary UDP question, retrying same-path TCP on TC or tunneled UDP timeout.
func (r *Resolver) Resolve(ctx context.Context, query []byte) ([]byte, error) {
	return r.resolve(ctx, query, false)
}

// ResolveTCP sends one ordinary TCP question via TCP, not via a UDP proxy.
func (r *Resolver) ResolveTCP(ctx context.Context, query []byte) ([]byte, error) {
	return r.resolve(ctx, query, true)
}
func (r *Resolver) resolve(ctx context.Context, query []byte, tcp bool) ([]byte, error) {
	if r == nil || r.cfg.Dial == nil {
		return nil, ErrUnbound
	}
	if ctx == nil {
		return nil, ErrInvalid
	}
	q, err := parseQuery(query)
	if err != nil {
		return nil, err
	}
	if err = ctx.Err(); err != nil {
		return nil, err
	}
	if r.cfg.IPv4Only && q.typ == 28 {
		return ipv4OnlyAnswer(query, q), nil
	}
	path, addr := r.decide(q.name)
	// Original case, flags and question stay in the key. ID alone changes.
	var key string
	if q.cacheable {
		transport := byte(0)
		if tcp {
			transport = 1
		}
		key = string([]byte{byte(path), transport}) + string(query[2:])
	}
	r.mu.Lock()
	if q.cacheable {
		if cached, hit := r.cached(key, query); hit {
			r.mu.Unlock()
			return cached, nil
		}
		if f, ok := r.flying[key]; ok {
			r.mu.Unlock()
			select {
			case <-f.done:
				if f.err != nil {
					return nil, f.err
				}
				return withID(f.wire, query), nil
			case <-ctx.Done():
				return nil, ctx.Err()
			}
		}
	}
	if r.active >= maxFlight {
		r.mu.Unlock()
		return nil, ErrBusy
	}
	r.active++
	var f *flight
	if q.cacheable {
		f = &flight{done: make(chan struct{})}
		r.flying[key] = f
	}
	r.mu.Unlock()
	reply, err := r.exchange(ctx, query, q, path, addr, tcp)
	if err != nil && ctx.Err() != nil {
		err = ctx.Err()
	}
	r.mu.Lock()
	defer r.mu.Unlock()
	r.active--
	if f != nil {
		if err == nil {
			r.store(key, reply, q)
			f.wire = append([]byte(nil), reply...)
		}
		f.err = err
		delete(r.flying, key)
		close(f.done)
	}
	return reply, err
}

func readFrame(c io.Reader, limit int) ([]byte, error) {
	var size [2]byte
	if _, err := io.ReadFull(c, size[:]); err != nil {
		return nil, err
	}
	n := int(binary.BigEndian.Uint16(size[:]))
	if n < 17 || n > limit {
		return nil, ErrInvalid
	}
	p := make([]byte, n)
	if _, err := io.ReadFull(c, p); err != nil {
		return nil, err
	}
	return p, nil
}
func writeFrame(c io.Writer, p []byte) error {
	frame := make([]byte, 2+len(p))
	binary.BigEndian.PutUint16(frame[:2], uint16(len(p)))
	copy(frame[2:], p)
	for len(frame) > 0 {
		n, e := c.Write(frame)
		if e != nil {
			return e
		}
		if n == 0 {
			return io.ErrShortWrite
		}
		frame = frame[n:]
	}
	return nil
}
