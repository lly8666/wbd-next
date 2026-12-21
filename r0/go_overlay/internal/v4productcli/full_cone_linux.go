//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"context"
	"crypto/rand"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"net"
	"net/netip"
	"os/exec"
	"strconv"
	"strings"
	"sync"
	"time"
)

const (
	fullConeIdle     = 120 * time.Second
	fullConeCapacity = 4096
)

type fullConeNft func(script string, args ...string) ([]byte, error)

func linuxFullConeNft(script string, args ...string) ([]byte, error) {
	cmd := exec.Command("nft", args...)
	if script != "" {
		cmd.Stdin = strings.NewReader(script)
	}
	b, err := cmd.CombinedOutput()
	if err != nil {
		return b, fmt.Errorf("nft: %w: %s", err, strings.TrimSpace(string(b)))
	}
	return b, nil
}

type fullConeMapping struct {
	socket    *net.UDPConn
	external  uint16
	created   time.Time
	uncertain bool
}

// A kernel table owns allocation and rewrite rules; socket reservation and
// NFQUEUE handling are shared by the CLI and direct nf_tables control paths.
type fullConeTableOps struct {
	backend string
	install func() error
	mapping func(netip.AddrPort, uint16, bool) error
	active  func() (map[netip.AddrPort]bool, error)
	remove  func() error
}

type ownedServerFullCone struct {
	table     string
	inside    netip.Prefix
	outside   netip.Addr
	ops       fullConeTableOps
	queue     *fullConeQueue
	mu        sync.Mutex
	entries   map[netip.AddrPort]fullConeMapping
	closing   bool
	halt      chan struct{}
	gcDone    chan struct{}
	queueDone chan struct{}
	queueErr  error
	failed    chan error // nil for the independent Android sharing owner
}

func fullConeRules(table, tun, underlay string, subnet netip.Prefix, outside netip.Addr, queue uint16) string {
	match := fmt.Sprintf("iifname %q oifname %q ip saddr %s ip protocol udp", tun, underlay, subnet)
	// Keep the normal Linux FORWARD and its conntrack classification:
	// inbound destination rewrite precedes conntrack; outbound source rewrite
	// follows normal firewall hooks. No ACCEPT rule overrides host filtering.
	// Queue reinjection resumes at the following base hook, hence two chains.
	return fmt.Sprintf(
		"table ip %s {\n"+
			" set known { type ipv4_addr . inet_service; }\n"+
			" map external { type ipv4_addr . inet_service : inet_service; }\n"+
			" set external_ports { type inet_service; }\n"+
			" map inside_addr { type inet_service : ipv4_addr; }\n"+
			" map inside_port { type inet_service : inet_service; }\n"+
			" set active { type ipv4_addr . inet_service; flags dynamic,timeout; timeout %ds; size %d; }\n"+
			" chain allocate {\n  type filter hook forward priority 90; policy accept;\n"+
			"  %s ip saddr . udp sport != @known queue num %d\n }\n"+
			" chain outbound {\n  type filter hook forward priority 91; policy accept;\n"+
			"  %s ip saddr . udp sport @known update @active { ip saddr . udp sport } udp sport set ip saddr . udp sport map @external ip saddr set %s\n }\n"+
			" chain inbound {\n  type filter hook prerouting priority -310; policy accept;\n"+
			"  iifname %q ip daddr %s udp dport @external_ports ip daddr set udp dport map @inside_addr udp dport set udp dport map @inside_port ip daddr . udp dport != @active drop\n }\n"+
			"}\n",
		table, int(fullConeIdle/time.Second), fullConeCapacity, match, queue, match, outside, underlay, outside)
}

func fullConeElementScript(table string, source netip.AddrPort, external uint16, add bool) string {
	base := " ip " + table + " "
	key := fmt.Sprintf("%s . %d", source.Addr(), source.Port())
	port := strconv.Itoa(int(external))
	if add {
		return "add element" + base + "known { " + key + " }\n" +
			"add element" + base + "external { " + key + " : " + port + " }\n" +
			"add element" + base + "external_ports { " + port + " }\n" +
			"add element" + base + "inside_addr { " + port + " : " + source.Addr().String() + " }\n" +
			"add element" + base + "inside_port { " + port + " : " + strconv.Itoa(int(source.Port())) + " }\n"
	}
	// The dynamic active entry already expired; do not delete it (ENOENT).
	return "delete element" + base + "known { " + key + " }\n" +
		"delete element" + base + "external { " + key + " }\n" +
		"delete element" + base + "external_ports { " + port + " }\n" +
		"delete element" + base + "inside_addr { " + port + " }\n" +
		"delete element" + base + "inside_port { " + port + " }\n"
}

func fullConeActive(raw []byte) (map[netip.AddrPort]bool, error) {
	var data struct {
		Nftables []struct {
			Set *struct {
				Name string
				Elem []json.RawMessage
			}
		}
	}
	if err := json.Unmarshal(raw, &data); err != nil {
		return nil, err
	}
	result := make(map[netip.AddrPort]bool)
	seen := false
	for _, obj := range data.Nftables {
		if obj.Set == nil || obj.Set.Name != "active" {
			continue
		}
		seen = true
		for _, el := range obj.Set.Elem {
			// Timeout elements are either a concat value or a timed
			// {"elem":{"val":{"concat":["IPv4",port]},...}} wrapper.
			var entry struct {
				Concat []json.RawMessage
				Elem   *struct {
					Val struct{ Concat []json.RawMessage }
				}
			}
			if err := json.Unmarshal(el, &entry); err != nil {
				return nil, err
			}
			if entry.Elem != nil {
				entry.Concat = entry.Elem.Val.Concat
			}
			if len(entry.Concat) != 2 {
				return nil, fmt.Errorf("invalid active IPv4 UDP tuple")
			}
			var host string
			var port uint16
			if err := json.Unmarshal(entry.Concat[0], &host); err != nil {
				return nil, err
			}
			if err := json.Unmarshal(entry.Concat[1], &port); err != nil {
				return nil, err
			}
			ip, err := netip.ParseAddr(host)
			if err != nil || !ip.Is4() || port == 0 {
				return nil, fmt.Errorf("invalid active IPv4 UDP tuple")
			}
			result[netip.AddrPortFrom(ip, port)] = true
		}
	}
	if !seen {
		return nil, fmt.Errorf("Full Cone active set missing")
	}
	return result, nil
}

func (n *ownedServerFullCone) learn(source netip.AddrPort) bool {
	if !n.inside.Contains(source.Addr()) || source.Port() == 0 {
		return false
	}
	n.mu.Lock()
	defer n.mu.Unlock()
	if n.closing {
		return false
	}
	if entry, ok := n.entries[source]; ok {
		return !entry.uncertain
	}
	if len(n.entries) >= fullConeCapacity {
		return false
	}
	// Reserve a distinct public port with the actual kernel socket allocator.
	// This socket never handles payloads: only registered mappings are decoded
	// in the nft fast path; any traffic during installation is not forwarded.
	s, err := net.ListenUDP("udp4", net.UDPAddrFromAddrPort(netip.AddrPortFrom(n.outside, 0)))
	if err != nil {
		return false
	}
	ext := s.LocalAddr().(*net.UDPAddr).AddrPort().Port()
	if err = n.ops.mapping(source, ext, true); err != nil {
		hold := n.ops.backend == "nft-netlink" && !fullConeNFTNoCommit(err)
		if hold {
			// A lost response can hide a committed atomic mapping. Do not
			// claim it learned or release its port to another socket.
			n.entries[source] = fullConeMapping{socket: s, external: ext, created: time.Now(), uncertain: true}
		} else {
			_ = s.Close()
		}
		log.Printf("V4_PUBLIC_SERVER_FULL_CONE_MAPPING_ERROR table=%s holding_reservation=%t err=%v", n.table, hold, err)
		return false
	}
	n.entries[source] = fullConeMapping{socket: s, external: ext, created: time.Now()}
	return true
}

func (n *ownedServerFullCone) reap(now time.Time) error {
	n.mu.Lock()
	defer n.mu.Unlock()
	if n.closing {
		return nil
	}
	var eligible []netip.AddrPort
	for source, entry := range n.entries {
		if !entry.uncertain && now.Sub(entry.created) >= fullConeIdle {
			eligible = append(eligible, source)
		}
	}
	if len(eligible) == 0 {
		return nil
	}
	active, err := n.ops.active()
	if err != nil {
		return err
	}
	for _, source := range eligible {
		if active[source] {
			continue
		}
		entry := n.entries[source]
		if err = n.ops.mapping(source, entry.external, false); err != nil {
			return err
		}
		_ = entry.socket.Close()
		delete(n.entries, source)
	}
	return nil
}

// Keep one IPv4 mapping address for the server lifetime. An explicit IPv4
// listener retains its address; auto/IPv6 listeners follow the kernel's
// address order for the selected NIC, not the remote's address family.
func serverFullConeIPv4(addresses []net.Addr, listener netip.Addr) (netip.Addr, error) {
	if listener.Is4() && !listener.IsUnspecified() {
		return chooseUnderlayAddress(addresses, listener)
	}
	for _, raw := range addresses {
		prefix, err := netip.ParsePrefix(raw.String())
		if err == nil && prefix.Addr().Is4() && prefix.Addr().IsGlobalUnicast() {
			return prefix.Addr(), nil
		}
	}
	return netip.Addr{}, nil
}

// The default applies to IPv4 UDP. An IPv6-only egress has no IPv4 NAT to
// enable, and must not disable an otherwise valid IPv6 listener. An explicit
// request still reports the missing requirement rather than claiming success.
func configureServerFullCone(c *config, addresses []net.Addr) (netip.Addr, error) {
	if c.role != "server" || !c.fullCone {
		return netip.Addr{}, nil
	}
	outside, err := serverFullConeIPv4(addresses, c.localIP)
	if err != nil {
		return netip.Addr{}, err
	}
	if outside.IsValid() {
		return outside, nil
	}
	if c.fullConeExplicit {
		return netip.Addr{}, fmt.Errorf("Full Cone UDP needs an IPv4 address on %s; select an IPv4-capable raw-interface or use --full-cone=false", c.rawInterface)
	}
	c.fullCone = false
	log.Printf("V4_PUBLIC_SERVER_FULL_CONE_NOT_APPLICABLE underlay=%s reason=no_usable_ipv4_egress enabled=0", c.rawInterface)
	return netip.Addr{}, nil
}

type serverFullConeOwner interface {
	Close() error
	Failures() <-chan error
}

// Stop the owned server through its existing context only for a dead
// process-wide NAT queue, never for ordinary loss or a single session.
func watchServerFullCone(ctx context.Context, failures <-chan error) (context.Context, func()) {
	live, cancel := context.WithCancelCause(ctx)
	done := make(chan struct{})
	go func() {
		defer close(done)
		select {
		case <-live.Done():
		case err := <-failures:
			if err != nil {
				cancel(fmt.Errorf("server Full Cone queue: %w", err))
			}
		}
	}()
	return live, func() { cancel(nil); <-done }
}

func installServerFullCone(c config, outside netip.Addr) (serverFullConeOwner, error) {
	prefix, err := netip.ParsePrefix(c.tunCIDR)
	if c.role != "server" || err != nil || !prefix.Addr().Is4() || !outside.Is4() || c.rawInterface == "" || c.tunName == "" || c.rawInterface == c.tunName {
		return nil, fmt.Errorf("invalid server Full Cone UDP scope")
	}
	var id [8]byte
	if _, err = rand.Read(id[:]); err != nil {
		return nil, err
	}
	table := "wbd_fc_" + hex.EncodeToString(id[:])
	num := uint16(32768) + (binary.BigEndian.Uint16(id[:2]) % 32767)
	inside := prefix.Masked()
	j := c.serviceNet()
	if err := j.setCone(&serverConeReceipt{Backend: "nft", ID: fullConeNFTProbeTable(table)}); err != nil {
		return nil, err
	}
	safeToFallback, netlinkErr := fullConeNFTPreflight(table, inside, outside, num)
	if netlinkErr == nil {
		return installOwnedServerFullCone(c, inside, outside, table, num,
			newFullConeNFTTable(table, c.tunName, c.rawInterface, inside, outside, num))
	}
	if !safeToFallback {
		return nil, fmt.Errorf("nf_tables Netlink probe could not verify its owned state: %w", netlinkErr)
	}
	if err := j.setCone(nil); err != nil {
		return nil, err
	}
	log.Printf("V4_PUBLIC_SERVER_FULL_CONE_NETLINK_UNAVAILABLE checking=nftables err=%q", netlinkErr)
	program := fullConeRules(table, c.tunName, c.rawInterface, inside, outside, num)
	// Select only before publishing rules. A committed installation error (even
	// if its cleanup seems to succeed) must not lead to a second live backend.
	if _, err = linuxFullConeNft(program, "--check", "-f", "-"); err == nil {
		return installOwnedServerFullCone(c, inside, outside, table, num, fullConeCLITable(linuxFullConeNft, table, program))
	}
	log.Printf("V4_PUBLIC_SERVER_FULL_CONE_NFT_UNAVAILABLE checking=iptables err=%q", err)
	fallback, fallbackErr := installIPTablesFullCone(c, inside, outside, table, num)
	if fallbackErr != nil {
		return nil, errors.Join(fmt.Errorf("nf_tables Netlink preflight: %w", netlinkErr), fmt.Errorf("nftables CLI preflight: %w", err), fallbackErr)
	}
	return fallback, nil
}

func fullConeCLITable(nft fullConeNft, table, program string) fullConeTableOps {
	remove := func() error {
		_, err := nft("delete table ip "+table+"\n", "-f", "-")
		return err
	}
	return fullConeTableOps{
		backend: "nftables",
		install: func() error {
			if _, err := nft(program, "-f", "-"); err != nil {
				return fmt.Errorf("install Full Cone UDP kernel table: %w", err)
			}
			if _, err := nft("", "list", "table", "ip", table); err != nil {
				return errors.Join(fmt.Errorf("Full Cone UDP kernel readback: %w", err), remove())
			}
			return nil
		},
		mapping: func(source netip.AddrPort, external uint16, add bool) error {
			_, err := nft(fullConeElementScript(table, source, external, add), "-f", "-")
			return err
		},
		active: func() (map[netip.AddrPort]bool, error) {
			b, err := nft("", "-j", "list", "set", "ip", table, "active")
			if err != nil {
				return nil, err
			}
			return fullConeActive(b)
		},
		remove: remove,
	}
}

func installOwnedServerFullCone(c config, inside netip.Prefix, outside netip.Addr, table string, num uint16, ops fullConeTableOps) (*ownedServerFullCone, error) {
	q, err := openFullConeQueue(num)
	if err != nil {
		return nil, fmt.Errorf("Full Cone UDP requires Linux nfnetlink_queue: %w", err)
	}
	n := &ownedServerFullCone{table: table, inside: inside, outside: outside, ops: ops, queue: q,
		entries: make(map[netip.AddrPort]fullConeMapping), halt: make(chan struct{}),
		gcDone: make(chan struct{}), queueDone: make(chan struct{})}
	if c.role == "server" {
		q.resumeOnDrops = true
		n.failed = make(chan error, 1)
	}
	j := c.serviceNet()
	record := &serverConeReceipt{Backend: "nft", ID: table}
	if ops.backend == "nftables" {
		record.Backend = "nftables"
	}
	if err = j.setCone(record); err != nil {
		return nil, errors.Join(err, q.Close())
	}
	if err = ops.install(); err != nil {
		return nil, errors.Join(err, q.Close())
	}
	if j != nil {
		handle, readErr := record.nftHandle()
		if readErr != nil {
			return nil, errors.Join(readErr, ops.remove(), q.Close())
		}
		seen := *record
		seen.Handle = handle
		if err = j.setCone(&seen); err != nil {
			return nil, errors.Join(err, ops.remove(), q.Close())
		}
	}
	go func() {
		defer close(n.queueDone)
		learn := n.learn
		if c.role == "tether" {
			// Resource exhaustion never blackholes ordinary tethering.
			// Only a committed mapping can open reverse DNAT.
			learn = func(src netip.AddrPort) bool { _ = n.learn(src); return true }
		}
		n.queueErr = q.Run(learn)
		if n.queueErr != nil {
			log.Printf("V4_PUBLIC_SERVER_FULL_CONE_QUEUE_FAILED table=%s err=%v", table, n.queueErr)
			if n.failed != nil {
				n.failed <- n.queueErr
			}
		}
	}()
	go func() {
		defer close(n.gcDone)
		ticker := time.NewTicker(2 * time.Second)
		defer ticker.Stop()
		for {
			select {
			case <-n.halt:
				return
			case now := <-ticker.C:
				if err := n.reap(now); err != nil {
					log.Printf("V4_PUBLIC_SERVER_FULL_CONE_GC_ERROR table=%s err=%v", table, err)
				}
			}
		}
	}()
	log.Printf("V4_PUBLIC_SERVER_FULL_CONE_APPLIED table=%s backend=%s tun_subnet=%s underlay=%s outside=%s idle_seconds=%d dataplane=kernel kernel_readback=1", table, ops.backend, n.inside, c.rawInterface, outside, int(fullConeIdle/time.Second))
	return n, nil
}

func (n *ownedServerFullCone) Failures() <-chan error { return n.failed }

func (n *ownedServerFullCone) Close() error {
	n.mu.Lock()
	if n.closing {
		n.mu.Unlock()
		return nil
	}
	n.closing = true
	close(n.halt)
	n.mu.Unlock()
	<-n.gcDone
	// Make all translations unreachable before returning ports to the OS.
	remove := n.ops.remove()
	queueErr := n.queue.Close()
	<-n.queueDone
	for _, entry := range n.entries {
		_ = entry.socket.Close()
	}
	if remove == nil {
		log.Printf("V4_PUBLIC_SERVER_FULL_CONE_STOP_DRAINED owned_table_deleted=1 backend=%s", n.ops.backend)
	}
	return errors.Join(remove, queueErr, n.queueErr)
}
