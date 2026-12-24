//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/netip"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"sync"
	"syscall"

	"golang.org/x/sys/unix"
)

// A single installed service owns this /run receipt. No packet or flow
// reaches it. Stop normally rolls back in process; ExecStopPost or the
// next start replays only these exact intents if the old process died.
const serviceForward = "/proc/sys/net/ipv4/ip_forward"
const managedNetworkPath = "/run/wbd-next/owned-server-network.json"

var serviceID = regexp.MustCompile("^[0-9a-f]{16}$")
var serviceIf = regexp.MustCompile("^[A-Za-z0-9_.:-]{1,15}$")

type serverRuleReceipt struct {
	Kind, Tag, Device, Source string
	Port                      uint16
	FullCone                  bool
}

type serverConeReceipt struct {
	Backend, ID, Tun, Underlay string
	Inside                     netip.Prefix
	Outside                    netip.Addr
	Queue                      uint16
	Handle                     uint64
}

type serviceNetworkReceipt struct {
	Boot, NetNS string
	Forward0    bool
	Rules       []serverRuleReceipt
	Cone        *serverConeReceipt
}

type serviceNetwork struct {
	path string
	lock *os.File
	mu   sync.Mutex
	row  serviceNetworkReceipt
}

func openServiceNetwork(path string) (*serviceNetwork, error) {
	if err := os.MkdirAll(filepath.Dir(path), 0755); err != nil {
		return nil, err
	}
	f, err := os.OpenFile(path+".lock", os.O_CREATE|os.O_RDWR|unix.O_NOFOLLOW, 0600)
	if err != nil {
		return nil, err
	}
	if err = unix.Flock(int(f.Fd()), unix.LOCK_EX|unix.LOCK_NB); err != nil {
		_ = f.Close()
		return nil, fmt.Errorf("another managed server owns its network: %w", err)
	}
	boot, bootErr := os.ReadFile("/proc/sys/kernel/random/boot_id")
	ns, nsErr := os.Readlink("/proc/self/ns/net")
	if err = errors.Join(bootErr, nsErr); err != nil {
		_ = f.Close()
		return nil, err
	}
	return &serviceNetwork{path: path, lock: f,
		row: serviceNetworkReceipt{Boot: strings.TrimSpace(string(boot)), NetNS: ns}}, nil
}
func (n *serviceNetwork) clear() error {
	err := os.Remove(n.path)
	if errors.Is(err, os.ErrNotExist) {
		return nil
	}
	return err
}
func (n *serviceNetwork) update(edit func(*serviceNetworkReceipt)) error {
	if n == nil {
		return nil
	}
	n.mu.Lock()
	defer n.mu.Unlock()
	next := n.row
	next.Rules = slices.Clone(next.Rules)
	edit(&next)
	b, err := json.Marshal(next)
	if err != nil {
		return err
	}
	if len(b) > 16*1024 {
		return errors.New("managed network receipt exceeds the bounded ownership scope")
	}
	if err = writeManagedFile(n.path, b, 0600); err != nil {
		return err
	}
	n.row = next
	return nil
}
func (n *serviceNetwork) rule(r serverRuleReceipt, add bool) error {
	return n.update(func(p *serviceNetworkReceipt) {
		i := slices.Index(p.Rules, r)
		if add && i < 0 {
			p.Rules = append(p.Rules, r)
		}
		if !add && i >= 0 {
			p.Rules = slices.Delete(p.Rules, i, i+1)
		}
	})
}
func (n *serviceNetwork) setCone(c *serverConeReceipt) error {
	return n.update(func(p *serviceNetworkReceipt) { p.Cone = c })
}

func (c config) serviceNet() *serviceNetwork {
	if c.management == nil {
		return nil
	}
	return c.management.network
}

func (r serverRuleReceipt) command() (tool, table string, args []string, err error) {
	if !serviceIf.MatchString(r.Device) {
		return "", "", nil, errors.New("invalid owned network device")
	}
	switch r.Kind {
	case "masquerade":
		if !strings.HasPrefix(r.Tag, "wbd-v4-") || !serviceID.MatchString(strings.TrimPrefix(r.Tag, "wbd-v4-")) {
			break
		}
		args, err = linuxMasqueradeRule(config{role: "server", tunCIDR: r.Source, rawInterface: r.Device, fullCone: r.FullCone}, r.Tag)
		return "iptables", "nat", append([]string{"POSTROUTING"}, args...), err
	case "private-peer":
        if !strings.HasPrefix(r.Tag, "wbd-next-peer-") || !serviceID.MatchString(strings.TrimPrefix(r.Tag, "wbd-next-peer-")) {
            break
        }
        return "iptables", "filter", privatePeerGuardRule(r.Device,r.Tag), nil
	case "private-peer-forward":
		if !strings.HasPrefix(r.Tag, "wbd-next-peer-forward-") || !serviceID.MatchString(strings.TrimPrefix(r.Tag, "wbd-next-peer-forward-")) {
			break
		}
		return "iptables", "filter", privatePeerForwardRule(r.Device,r.Tag), nil
	case "rst":
		if !strings.HasPrefix(r.Tag, "wbd-next-managed-") || !serviceID.MatchString(strings.TrimPrefix(r.Tag, "wbd-next-managed-")) || r.Port == 0 {
			break
		}
		src, e := netip.ParseAddr(r.Source)
		if e != nil || !usableOuterAddr(src) {
			break
		}
		return managedRSTTool(src), "filter", managedRSTRule(r.Device, src, r.Port, r.Tag), nil
	}
	return "", "", nil, errors.New("invalid owned network rule receipt")
}

type serviceNetworkCommand func(string, ...string) ([]byte, error)

func serviceNetworkExec(tool string, args ...string) ([]byte, error) {
	cmd := exec.Command(tool, args...)
	// Compare the GNU/xtables absence diagnostic, never swallow permission
	// failures or other errors reported under the same exit code.
	cmd.Env = append(os.Environ(), "LC_ALL=C")
	b, err := cmd.CombinedOutput()
	if err != nil {
		return b, fmt.Errorf("%s: %w: %s", tool, err, strings.TrimSpace(string(b)))
	}
	return b, nil
}

func serviceIPAbsent(b []byte) bool {
	s := strings.ToLower(string(b))
	return strings.Contains(s, "bad rule (does a matching rule exist in that chain?)") ||
		strings.Contains(s, "no chain/target/match by that name") ||
		strings.Contains(s, "chain") && strings.Contains(s, "does not exist")
}
func removeServiceIPRule(run serviceNetworkCommand, tool, table string, args []string) error {
	action := func(op string) ([]byte, error) {
		return run(tool, append([]string{"-w", "3", "-t", table, op}, args...)...)
	}
	if b, err := action("-C"); err != nil {
		if serviceIPAbsent(b) {
			return nil
		}
		return err
	}
	_, err := action("-D")
	return err
}

func (c serverConeReceipt) nftHandle() (uint64, error) {
	if c.Backend == "nft" {
		return fullConeNFTTableHandle(c.ID)
	}
	b, err := linuxFullConeNft("", "-a", "-j", "list", "table", "ip", c.ID)
	if err != nil {
		if strings.Contains(string(b), "No such file or directory") {
			return 0, unix.ENOENT
		}
		return 0, err
	}
	var readback struct {
		Nftables []struct {
			Table *struct {
				Family, Name string
				Handle       uint64
			}
		}
	}
	if err = json.Unmarshal(b, &readback); err != nil {
		return 0, err
	}
	for _, entry := range readback.Nftables {
		if t := entry.Table; t != nil && t.Family == "ip" && t.Name == c.ID && t.Handle != 0 {
			return t.Handle, nil
		}
	}
	return 0, errors.New("owned nftables CLI table identity not found")
}

func (c serverConeReceipt) clean(run serviceNetworkCommand) error {
	if c.Backend == "nft" || c.Backend == "nftables" {
		name := strings.TrimPrefix(strings.TrimPrefix(c.ID, "wbd_fc_"), "probe_")
		if !strings.HasPrefix(c.ID, "wbd_fc_") || !serviceID.MatchString(name) {
			return errors.New("invalid owned nftables table receipt")
		}
		handle, err := c.nftHandle()
		if errors.Is(err, unix.ENOENT) || errors.Is(err, unix.EOPNOTSUPP) ||
			errors.Is(err, unix.ENOPROTOOPT) || errors.Is(err, unix.EPROTONOSUPPORT) {
			return nil
		}
		if err != nil {
			return err
		}
		if c.Handle != 0 && handle != c.Handle {
			return errors.New("owned nftables table identity changed; left intact")
		}
		if c.Backend == "nft" {
			return fullConeNFTDeleteOwnedTable(c.ID, handle)
		}
		// The compatibility frontend uses the same kernel table handle.
		_, delErr := linuxFullConeNft("delete table ip handle "+strconv.FormatUint(handle, 10)+"\n", "-f", "-")
		_, readErr := c.nftHandle()
		if errors.Is(readErr, unix.ENOENT) {
			return nil
		}
		if readErr == nil {
			readErr = errors.New("owned CLI nftables table still present")
		}
		return errors.Join(delErr, readErr)
	}

	if (c.Backend != "iptables-nft" && c.Backend != "iptables-legacy") ||
		!strings.HasPrefix(c.ID, "wbd_fc_") || !serviceID.MatchString(strings.TrimPrefix(c.ID, "wbd_fc_")) ||
		!serviceIf.MatchString(c.Tun) || !serviceIf.MatchString(c.Underlay) || c.Tun == c.Underlay ||
		!c.Inside.IsValid() || !c.Inside.Addr().Is4() || !c.Outside.Is4() || c.Queue < 32768 || c.Queue > 65534 {
		return errors.New("invalid owned Full Cone iptables receipt")
	}
	// Use the frontend that made these chains, even if alternatives
	// changed. Older iptables only has the legacy frontend name.
	front := c.Backend
	if _, err := exec.LookPath(front); err != nil {
		f, frontErr := openFullConeIPTables()
		if frontErr != nil || f.backend != c.Backend {
			return fmt.Errorf("owned Full Cone original frontend unavailable: %w", errors.Join(err, frontErr))
		}
		front = "iptables"
	}
	rules := fullConeIPTablesRules(c.ID, c.Tun, c.Underlay, c.Inside, c.Outside, c.Queue)
	// Verify private chains before altering any hooks. Raw only contains
	// the existing per-mapping rules; do not remove foreign additions.
	var chains []string
	for _, table := range []string{"raw", "security"} {
		b, err := run(front, "-w", "3", "-t", table, "-S", c.ID)
		if err != nil {
			if serviceIPAbsent(b) {
				continue
			}
			return err
		}
		if !ownedConeChain(string(b), table, c) {
			return fmt.Errorf("owned Full Cone chain %s/%s has foreign state; left intact", table, c.ID)
		}
		chains = append(chains, table)
	}
	for _, r := range rules[1:] {
		if err := removeServiceIPRule(run, front, r.table, r.args); err != nil {
			return err
		}
	}
	for _, table := range chains {
		if _, err := run(front, "-w", "3", "-t", table, "-F", c.ID); err != nil {
			return err
		}
		if _, err := run(front, "-w", "3", "-t", table, "-X", c.ID); err != nil {
			return err
		}
	}
	return nil
}

func ownedConeChain(out, table string, c serverConeReceipt) bool {
	rows := strings.Split(strings.TrimSpace(out), "\n")
	if len(rows) == 0 || rows[0] != "-N "+c.ID {
		return false
	}
	if table == "security" {
		return len(rows) == 1 || len(rows) == 2 && rows[1] == "-A "+c.ID+" -j NFQUEUE --queue-num "+strconv.Itoa(int(c.Queue))
	}
	for _, line := range rows[1:] {
		w := strings.Fields(line)
		if len(w) != 12 || strings.Join(w[:7], " ") != "-A "+c.ID+" -p udp -m udp --dport" ||
			strings.Join(w[8:], " ") != "-j NFQUEUE --queue-num "+strconv.Itoa(int(c.Queue)+1) {
			return false
		}
		if p, err := strconv.ParseUint(w[7], 10, 16); err != nil || p == 0 {
			return false
		}
	}
	return true
}

func (n *serviceNetwork) reap() error { return n.reapWith(serviceNetworkExec, serviceForward) }

func (n *serviceNetwork) reapWith(run serviceNetworkCommand, forwardPath string) error {
	f, err := os.OpenFile(n.path, os.O_RDONLY|unix.O_NOFOLLOW, 0)
	if errors.Is(err, os.ErrNotExist) {
		return nil
	}
	if err != nil {
		return err
	}
	defer f.Close()
	st, err := f.Stat()
	if err != nil {
		return err
	}
	id, ok := st.Sys().(*syscall.Stat_t)
	if !ok || !st.Mode().IsRegular() || st.Mode().Perm() != 0600 ||
		int(id.Uid) != os.Geteuid() || st.Size() > 16*1024 {
		return errors.New("invalid managed network receipt file")
	}
	var p serviceNetworkReceipt
	if err = json.NewDecoder(io.LimitReader(f, 16*1024)).Decode(&p); err != nil {
		return err
	}
	if p.Boot != n.row.Boot || p.NetNS != n.row.NetNS {
		return errors.New("managed network receipt belongs to another boot or network namespace")
	}
	if p.Cone != nil {
		err = p.Cone.clean(run)
	}
	for i := len(p.Rules) - 1; i >= 0; i-- {
		tool, table, args, e := p.Rules[i].command()
		if e == nil {
			e = removeServiceIPRule(run, tool, table, args)
		}
		err = errors.Join(err, e)
	}
	if err == nil && p.Forward0 {
		b, e := os.ReadFile(forwardPath)
		if e == nil && strings.TrimSpace(string(b)) == "1" {
			e = os.WriteFile(forwardPath, []byte("0\n"), 0644)
		}
		err = e
	}
	if err != nil {
		return fmt.Errorf("managed network recovery incomplete; kept receipt: %w", err)
	}
	if err = n.clear(); err != nil {
		return err
	}
	fmt.Println("WBD_MANAGED_SERVER_NETWORK_RECOVERED owned_receipt=1")
	return nil
}

func recoverServiceNetwork() error {
	n, err := openServiceNetwork(managedNetworkPath)
	if err != nil {
		return err
	}
	defer n.lock.Close()
	return n.reap()
}
