//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"encoding/binary"
	"errors"
	"fmt"
	"log"
	"net"
	"net/netip"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"time"
)

// iptables has no nft packet-expression rewrite or timeout map. Use its
// standard NFQUEUE target at the same ingress/routing boundary instead.
// The nftables backend remains the kernel dataplane; this compatibility
// backend copies and reinjects each scoped IPv4 UDP datagram.
const (
	fcqIPv4PreRouting = 0
	fcqIPv4Forward    = 2
)

type fullConeIPTables struct {
	backend string
	run     func(...string) error
}

func openFullConeIPTables() (fullConeIPTables, error) {
	name, err := exec.LookPath("iptables")
	if err != nil {
		return fullConeIPTables{}, fmt.Errorf("iptables executable: %w", err)
	}
	// Keep the system-selected variant for the entire owner lifetime. xtables
	// multicall needs the original frontend name in argv[0].
	path, err := filepath.EvalSymlinks(name)
	if err != nil {
		return fullConeIPTables{}, fmt.Errorf("resolve iptables: %w", err)
	}
	command := func(args ...string) ([]byte, error) {
		cmd := exec.Command(path, args...)
		cmd.Args[0] = name
		return cmd.CombinedOutput()
	}
	b, err := command("--version")
	if err != nil {
		return fullConeIPTables{}, fmt.Errorf("iptables version readback: %w: %s", err, strings.TrimSpace(string(b)))
	}
	var backend string
	switch {
	case strings.Contains(string(b), "(nf_tables)"):
		backend = "iptables-nft"
	case strings.Contains(string(b), "(legacy)"):
		backend = "iptables-legacy"
	default:
		// Upstream before 1.8 had only the legacy backend and no suffix.
		var major, minor int
		if n, _ := fmt.Sscanf(string(b), "iptables v%d.%d", &major, &minor); n == 2 && major == 1 && minor < 8 {
			backend = "iptables-legacy"
		} else {
			return fullConeIPTables{}, fmt.Errorf("unrecognized iptables backend: %q", strings.TrimSpace(string(b)))
		}
	}
	return fullConeIPTables{backend, func(args ...string) error {
		b, err := command(append([]string{"-w", "3"}, args...)...)
		if err != nil {
			return fmt.Errorf("%s %s: %w: %s", backend, strings.Join(args, " "), err, strings.TrimSpace(string(b)))
		}
		return nil
	}}, nil
}

type fcqIPTablesRule struct {
	table string
	args  []string
}

func (r fcqIPTablesRule) apply(ip fullConeIPTables, op string) error {
	return ip.run(append([]string{"-t", r.table, op}, r.args...)...)
}

func fullConeIPTablesRules(id, tun, underlay string, inside netip.Prefix, outside netip.Addr, queue uint16) []fcqIPTablesRule {
	return []fcqIPTablesRule{
		{"security", []string{id, "-j", "NFQUEUE", "--queue-num", strconv.Itoa(int(queue))}},
		{"raw", []string{"PREROUTING", "-i", underlay, "-d", outside.String(), "-p", "udp", "-j", id}},
		// security/FORWARD is after ordinary filter/FORWARD, and still
		// supplies both interfaces. Do not accept/mark traffic through the
		// host's own filter table or use a POSTROUTING subnet-only match.
		{"security", []string{"FORWARD", "-i", tun, "-o", underlay, "-s", inside.String(), "-p", "udp", "-j", id}},
	}
}

func fullConeIPTablesPortRule(id string, external, queue uint16) fcqIPTablesRule {
	return fcqIPTablesRule{"raw", []string{id, "-p", "udp", "--dport", strconv.Itoa(int(external)), "-j", "NFQUEUE", "--queue-num", strconv.Itoa(int(queue))}}
}

type fcqIPTablesMapping struct {
	socket   *net.UDPConn
	source   netip.AddrPort
	external uint16
	last     time.Time
}

type ownedIPTablesFullCone struct {
	id      string
	inside  netip.Prefix
	outside netip.Addr
	cmd     fullConeIPTables
	out, in *fullConeQueue
	undo    []func() error

	mu        sync.Mutex
	bySource  map[netip.AddrPort]*fcqIPTablesMapping
	byPort    map[uint16]*fcqIPTablesMapping
	closing   bool
	halt      chan struct{}
	wg        sync.WaitGroup
	queueErr  [2]error
	failed    chan error
	closeOnce sync.Once
	closeErr  error
}

func installIPTablesFullCone(c config, inside netip.Prefix, outside netip.Addr, id string, num uint16) (*ownedIPTablesFullCone, error) {
	// Reinjection must not meet the same rule again once rewritten.
	if inside.Contains(outside) {
		return nil, fmt.Errorf("Full Cone iptables backend requires a tunnel subnet distinct from the egress IPv4 address")
	}
	cmd, err := openFullConeIPTables()
	if err != nil {
		return nil, err
	}
	for _, base := range [][2]string{{"raw", "PREROUTING"}, {"security", "FORWARD"}} {
		if err := cmd.run("-t", base[0], "-S", base[1]); err != nil {
			return nil, fmt.Errorf("Full Cone iptables requires %s/%s: %w", base[0], base[1], err)
		}
	}
	f := &ownedIPTablesFullCone{id: id, inside: inside, outside: outside, cmd: cmd,
		bySource: make(map[netip.AddrPort]*fcqIPTablesMapping), byPort: make(map[uint16]*fcqIPTablesMapping), halt: make(chan struct{}), failed: make(chan error, 2)}
	f.out, err = openFullConeQueueRange(num, fcqCopyFull)
	if err != nil {
		return nil, fmt.Errorf("open outbound Full Cone NFQUEUE: %w", err)
	}
	f.in, err = openFullConeQueueRange(num+1, fcqCopyFull)
	if err != nil {
		return nil, errors.Join(fmt.Errorf("open inbound Full Cone NFQUEUE: %w", err), f.out.Close())
	}
	if err := c.serviceNet().setCone(&serverConeReceipt{Backend: cmd.backend, ID: id, Tun: c.tunName, Underlay: c.rawInterface, Inside: inside, Outside: outside, Queue: num}); err != nil {
		return nil, errors.Join(err, f.in.Close(), f.out.Close())
	}
	if err := f.installRules(c.tunName, c.rawInterface); err != nil {
		return nil, errors.Join(err, f.removeRules(), f.in.Close(), f.out.Close())
	}
	f.wg.Add(3)
	go f.watch(0, f.out, true)
	go f.watch(1, f.in, false)
	go f.gc()
	log.Printf("V4_PUBLIC_SERVER_FULL_CONE_APPLIED table=%s backend=%s tun_subnet=%s underlay=%s outside=%s idle_seconds=%d dataplane=nfqueue_userspace kernel_readback=1",
		id, cmd.backend, inside, c.rawInterface, outside, int(fullConeIdle/time.Second))
	return f, nil
}

func (f *ownedIPTablesFullCone) installRules(tun, underlay string) error {
	for _, table := range []string{"raw", "security"} {
		table := table
		if err := f.cmd.run("-t", table, "-N", f.id); err != nil {
			return err
		}
		f.undo = append(f.undo, func() error { return f.cmd.run("-t", table, "-X", f.id) })
		if err := f.cmd.run("-t", table, "-S", f.id); err != nil {
			return err
		}
	}
	for _, r := range fullConeIPTablesRules(f.id, tun, underlay, f.inside, f.outside, f.out.number) {
		r := r
		if err := r.apply(f.cmd, "-A"); err != nil {
			return err
		}
		f.undo = append(f.undo, func() error { return r.apply(f.cmd, "-D") })
		if err := r.apply(f.cmd, "-C"); err != nil {
			return err
		}
	}
	return nil
}

func (f *ownedIPTablesFullCone) removeRules() error {
	var err error
	for i := len(f.undo) - 1; i >= 0; i-- {
		err = errors.Join(err, f.undo[i]())
	}
	return err
}

func (f *ownedIPTablesFullCone) watch(index int, q *fullConeQueue, outbound bool) {
	defer f.wg.Done()
	f.queueErr[index] = q.run(func(p fcqQueuedPacket) (uint32, []byte) { return f.packet(p, outbound) })
	if err := f.queueErr[index]; err != nil {
		log.Printf("V4_PUBLIC_SERVER_FULL_CONE_QUEUE_FAILED table=%s backend=%s outbound=%t err=%v", f.id, f.cmd.backend, outbound, err)
		f.failed <- err
	}
}

func (f *ownedIPTablesFullCone) packet(p fcqQueuedPacket, outbound bool) (uint32, []byte) {
	d, ok := fullConeDatagram(p)
	if !ok || (outbound && p.hook != fcqIPv4Forward) || (!outbound && p.hook != fcqIPv4PreRouting) {
		return fcqDrop, nil
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.closing {
		return fcqDrop, nil
	}
	now := time.Now()
	if outbound {
		if !f.inside.Contains(d.src.Addr()) {
			return fcqDrop, nil
		}
		entry := f.bySource[d.src]
		if entry == nil {
			entry = f.learn(d.src)
			if entry == nil {
				return fcqDrop, nil
			}
		}
		entry.last = now
		d.rewrite(true, netip.AddrPortFrom(f.outside, entry.external))
	} else {
		entry := f.byPort[d.dst.Port()]
		if d.dst.Addr() != f.outside || entry == nil || now.Sub(entry.last) >= fullConeIdle {
			return fcqDrop, nil
		}
		d.rewrite(false, entry.source)
	}
	// NF_ACCEPT would skip the rest of this iptables hook (including rules
	// and policy after the jump). Replay only the actual modified packet:
	// its rewritten address now misses our source/destination predicate.
	return fcqRepeat, d.payload
}

func (f *ownedIPTablesFullCone) learn(source netip.AddrPort) *fcqIPTablesMapping {
	if len(f.bySource) >= fullConeCapacity {
		return nil
	}
	s, err := net.ListenUDP("udp4", net.UDPAddrFromAddrPort(netip.AddrPortFrom(f.outside, 0)))
	if err != nil {
		log.Printf("V4_PUBLIC_SERVER_FULL_CONE_MAPPING_ERROR table=%s backend=%s err=%v", f.id, f.cmd.backend, err)
		return nil
	}
	ext := s.LocalAddr().(*net.UDPAddr).AddrPort().Port()
	if err := fullConeIPTablesPortRule(f.id, ext, f.in.number).apply(f.cmd, "-A"); err != nil {
		_ = s.Close()
		log.Printf("V4_PUBLIC_SERVER_FULL_CONE_MAPPING_ERROR table=%s backend=%s err=%v", f.id, f.cmd.backend, err)
		return nil
	}
	entry := &fcqIPTablesMapping{socket: s, source: source, external: ext}
	f.bySource[source], f.byPort[ext] = entry, entry
	return entry
}

func (f *ownedIPTablesFullCone) gc() {
	defer f.wg.Done()
	timer := time.NewTicker(2 * time.Second)
	defer timer.Stop()
	for {
		select {
		case <-f.halt:
			return
		case now := <-timer.C:
			f.mu.Lock()
			if !f.closing {
				for _, entry := range f.bySource {
					if now.Sub(entry.last) < fullConeIdle {
						continue
					}
					if err := f.deletePortRule(entry.external); err != nil {
						log.Printf("V4_PUBLIC_SERVER_FULL_CONE_GC_ERROR table=%s backend=%s err=%v", f.id, f.cmd.backend, err)
						continue
					}
					delete(f.bySource, entry.source)
					delete(f.byPort, entry.external)
					_ = entry.socket.Close()
				}
			}
			f.mu.Unlock()
		}
	}
}

func (f *ownedIPTablesFullCone) deletePortRule(port uint16) error {
	return fullConeIPTablesPortRule(f.id, port, f.in.number).apply(f.cmd, "-D")
}

func (f *ownedIPTablesFullCone) Failures() <-chan error { return f.failed }

func (f *ownedIPTablesFullCone) Close() error {
	f.closeOnce.Do(func() {
		f.mu.Lock()
		f.closing = true
		close(f.halt)
		f.mu.Unlock()
		// With admission closed and the maps frozen, unpublish all exact
		// owned rules before freeing the queues and UDP socket reservations.
		var remove error
		for _, entry := range f.bySource {
			remove = errors.Join(remove, f.deletePortRule(entry.external))
		}
		remove = errors.Join(remove, f.removeRules())
		outErr, inErr := f.out.Close(), f.in.Close()
		f.wg.Wait()
		var sockets error
		for _, entry := range f.bySource {
			sockets = errors.Join(sockets, entry.socket.Close())
		}
		f.closeErr = errors.Join(remove, outErr, inErr, f.queueErr[0], f.queueErr[1], sockets)
		if f.closeErr == nil {
			log.Printf("V4_PUBLIC_SERVER_FULL_CONE_STOP_DRAINED owned_table_deleted=1 backend=%s", f.cmd.backend)
		}
	})
	return f.closeErr
}

type fcqIPv4UDP struct {
	src, dst netip.AddrPort
	payload  []byte
	ihl      int
}

func fullConeDatagram(p fcqQueuedPacket) (fcqIPv4UDP, bool) {
	b := p.payload
	s := p.source()
	if !s.IsValid() || p.size != uint32(len(b)) || int(binary.BigEndian.Uint16(b[2:4])) != len(b) {
		return fcqIPv4UDP{}, false
	}
	ihl := int(b[0]&15) * 4
	dst := netip.AddrFrom4([4]byte(b[16:20]))
	return fcqIPv4UDP{s, netip.AddrPortFrom(dst, binary.BigEndian.Uint16(b[ihl+2:])), b, ihl}, true
}

// Apply the RFC 1624 one's-complement header delta. A corrupt UDP checksum
// stays corrupt; don't replace it with a freshly computed valid checksum.
// NFQUEUE without GSO completes CHECKSUM_PARTIAL before copying the packet.
func fullConeChecksumReplace(checksum, old, next uint16) uint16 {
	sum := uint32(^checksum) + uint32(^old) + uint32(next)
	sum = (sum & 0xffff) + (sum >> 16)
	sum = (sum & 0xffff) + (sum >> 16)
	return ^uint16(sum)
}

func (d fcqIPv4UDP) rewrite(source bool, next netip.AddrPort) {
	off, port := 16, d.ihl+2
	if source {
		off, port = 12, d.ihl
	}
	p := d.payload
	ipSum := binary.BigEndian.Uint16(p[10:12])
	udpSum := binary.BigEndian.Uint16(p[d.ihl+6:])
	checkUDP := udpSum != 0 // IPv4 UDP's optional disabled checksum.
	addr := next.Addr().As4()
	for i := 0; i < 4; i += 2 {
		before := binary.BigEndian.Uint16(p[off+i:])
		after := binary.BigEndian.Uint16(addr[i:])
		ipSum = fullConeChecksumReplace(ipSum, before, after)
		if checkUDP {
			udpSum = fullConeChecksumReplace(udpSum, before, after)
		}
	}
	if checkUDP {
		udpSum = fullConeChecksumReplace(udpSum, binary.BigEndian.Uint16(p[port:]), next.Port())
		if udpSum == 0 {
			udpSum = 0xffff
		}
		binary.BigEndian.PutUint16(p[d.ihl+6:], udpSum)
	}
	copy(p[off:], addr[:])
	binary.BigEndian.PutUint16(p[10:12], ipSum)
	binary.BigEndian.PutUint16(p[port:], next.Port())
}
