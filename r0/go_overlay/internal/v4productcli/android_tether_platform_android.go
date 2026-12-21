//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"context"
	"errors"
	"log"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"syscall"
	"time"

	"github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
)

const androidTetherPrepBase = "/data/local/tmp/wbd-next-root/share-platform"
const androidTetherPrepHardware = "/data/local/tmp/wbd-next-root/share-platform/tether-offload-journal"
const androidTetherPrepBPF = "tether-bpf-journal.json"

type androidPreparedTetherBPF struct {
	scope androidLiveTetherScope
	path  string
	owner *rootjournal.TetherBPFOwner
}
type androidTetherPlatform struct {
	dir, generation, boot string
	fwd                   *rootjournal.TetherPlatformForwardOwner
	hal                   *rootjournal.TetherOffloadOwner
	fwdAttempted          bool
	bpf                   []androidPreparedTetherBPF
}

// Only the Android command entry owns this. Its live worker ends before
// the unchanged transport entry returns, and takes ownership exactly once.
var androidEarlySharing *androidTetherPlatform

func androidNDCSharing(args ...string) (string, error) {
	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
	defer cancel()
	out, e := exec.CommandContext(ctx, "ndc", args...).Output()
	return string(out), e
}

// App-owned child chains are committed in a single operation per family
// table. Never flush Android or rely on an unowned netd NAT registration.
func androidShareFirewallBatch(table string, rows [][]string) error {
	if table != "filter" && table != "nat" {
		return errors.New("invalid Android sharing table")
	}
	return androidSharingFirewallRestore(table, rows)
}

// The optional probes must be counter-only. They cannot set a verdict,
// destination, connmark or packet mark even in diagnostic mode.
func androidTetherStageBatch(table string, rows [][]string) error {
	if table != "raw" && table != "mangle" {
		return errors.New("invalid Android sharing diagnostic table")
	}
	for _, row := range rows {
		if len(row) == 0 || (row[0] != "-I" && row[0] != "-A") {
			return errors.New("invalid Android sharing diagnostic operation")
		}
		for _, token := range row {
			switch token {
			case "-j", "--jump", "-g", "--goto":
				return errors.New("Android sharing diagnostic requires counters only")
			}
		}
	}
	return androidSharingFirewallRestore(table, rows)
}

func androidSharingFirewallRestore(table string, rows [][]string) error {
	var b strings.Builder
	b.WriteString("*" + table + "\n")
	for _, row := range rows {
		for _, word := range row {
			if word == "" || strings.ContainsAny(word, " \r\n\t") {
				return errors.New("invalid owned Android firewall batch token")
			}
		}
		b.WriteString(strings.Join(row, " ") + "\n")
	}
	b.WriteString("COMMIT\n")
	ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, "iptables-restore", "-w", "2", "-n")
	cmd.Env = append(os.Environ(), "LC_ALL=C")
	cmd.Stdin = strings.NewReader(b.String())
	return cmd.Run()
}
func androidIPv4Forwarding() bool {
	b, e := os.ReadFile("/proc/sys/net/ipv4/ip_forward")
	return e == nil && strings.TrimSpace(string(b)) == "1"
}
func androidTetherBoot() string {
	b, _ := os.ReadFile("/proc/sys/kernel/random/boot_id")
	return strings.TrimSpace(string(b))
}
func recoverAndroidPlatformSharing() error {
	if androidEarlySharing != nil {
		return nil
	}
	st, e := os.Lstat(androidTetherPrepBase)
	if errors.Is(e, os.ErrNotExist) {
		return nil
	}
	if e != nil || !st.IsDir() || st.Mode().Perm() != 0700 {
		return errors.New("invalid Android platform sharing directory")
	}
	var result error
	for n := 1; n <= 4; n++ {
		path := filepath.Join(androidTetherPrepBase, "bpf"+string(rune('0'+n)), androidTetherPrepBPF)
		if _, e := os.Lstat(path); !errors.Is(e, os.ErrNotExist) {
			result = errors.Join(result, rootjournal.RecoverAndroidTetherBPF(path))
		}
	}
	result = errors.Join(result, rootjournal.RecoverTetherOffload(tetherSettings, androidTetherPrepHardware))
	result = errors.Join(result, rootjournal.RecoverTetherPlatformForward(androidNDCSharing,
		filepath.Join(androidTetherPrepBase, rootjournal.TetherPlatformForwardJournal), androidTetherBoot()))
	return result
}
func platformShareArg(args []string, name string) string {
	for i, a := range args {
		if a == name && i+1 < len(args) {
			return args[i+1]
		}
		if v, ok := strings.CutPrefix(a, name+"="); ok {
			return v
		}
	}
	return ""
}
func platformPrivateRoot(st os.FileInfo, e error) bool {
	if e != nil || !st.IsDir() || st.Mode().Perm() != 0700 {
		return false
	}
	id, ok := st.Sys().(*syscall.Stat_t)
	return ok && id.Uid == 0
}
func newAndroidTetherPlatform(snapshotPath string) *androidTetherPlatform {
	if !androidTetherSnapshotPath.MatchString(snapshotPath) {
		return nil
	}
	parent := filepath.Dir(androidTetherPrepBase)
	if _, e := os.Lstat(parent); errors.Is(e, os.ErrNotExist) {
		_ = os.Mkdir(parent, 0700)
	}
	if !platformPrivateRoot(os.Lstat(parent)) {
		return nil
	}
	if e := os.Mkdir(androidTetherPrepBase, 0700); e != nil && !errors.Is(e, os.ErrExist) {
		return nil
	}
	if !platformPrivateRoot(os.Lstat(androidTetherPrepBase)) {
		return nil
	}
	name := strings.TrimSuffix(strings.TrimPrefix(filepath.Base(snapshotPath), "wbd-tether-"), ".state")
	return &androidTetherPlatform{dir: androidTetherPrepBase, generation: name, boot: androidTetherBoot()}
}
func (p *androidTetherPlatform) forwardAvailable() bool {
	if p == nil {
		return androidIPv4Forwarding()
	}
	if p.fwd == nil && !p.fwdAttempted {
		p.fwdAttempted = true
		f, e := rootjournal.NewTetherPlatformForward(androidNDCSharing,
			filepath.Join(p.dir, rootjournal.TetherPlatformForwardJournal), p.generation, p.boot, androidIPv4Forwarding)
		if e == nil {
			p.fwd = f
			log.Print("V4_PUBLIC_ANDROID_TETHER_PLATFORM_NETD_READY")
			return true
		}
		// Like the upstream design, accept an active software path when
		// netd is not available, but never force-write a global sysctl.
		log.Print("V4_PUBLIC_ANDROID_TETHER_PLATFORM_NETD_UNAVAILABLE")
	}
	return androidIPv4Forwarding()
}
func (p *androidTetherPlatform) releaseForward() error {
	if p == nil {
		return nil
	}
	e := p.fwd.Stop()
	p.fwd = nil
	p.fwdAttempted = false
	return e
}
func (p *androidTetherPlatform) releaseUnclaimedBPF() {
	if p == nil {
		return
	}
	for i := range p.bpf {
		if e := p.bpf[i].owner.Stop(true); e != nil {
			log.Print("V4_PUBLIC_ANDROID_TETHER_AUTO_BPF_UNAVAILABLE")
		}
	}
	p.bpf = nil
}
func (p *androidTetherPlatform) takePreBPF(scope androidLiveTetherScope) (*rootjournal.TetherBPFOwner, string) {
	if p == nil {
		return nil, ""
	}
	for i, v := range p.bpf {
		if v.scope.name == scope.name && v.scope.index == scope.index && v.scope.prefix == scope.prefix {
			p.bpf = append(p.bpf[:i], p.bpf[i+1:]...)
			return v.owner, v.path
		}
	}
	return nil, ""
}
func (p *androidTetherPlatform) prepare(s androidTetherDesired, physical, tun string) {
	dump, e := tetherLiveDump()
	if e != nil {
		dump = ""
	}
	active, _ := androidAddReportedTetherScopes(dump, physical, tun, s.scopes)
	desired := make([]androidLiveTetherScope, 0, len(active))
	for _, v := range active {
		if v.name != physical && v.name != tun && androidScopeLive(v) {
			desired = append(desired, v)
		}
	}
	if len(desired) == 0 || !p.forwardAvailable() {
		return
	}
	h := rootjournal.TetherHardwareObservation(rootjournal.ReadTetherHALView(dump), s.halSignal)
	if h != rootjournal.TetherHardwareInactive {
		return
	}
	p.hal, e = rootjournal.ArmTetherOffload(tetherSettings, androidTetherPrepHardware, h)
	if e != nil || p.hal == nil {
		return
	}
	for i, v := range desired {
		dir := filepath.Join(p.dir, "bpf"+string(rune('1'+i)))
		if e = os.Mkdir(dir, 0700); e != nil && !errors.Is(e, os.ErrExist) {
			continue
		}
		path := filepath.Join(dir, androidTetherPrepBPF)
		members := androidNamedTetherBridgeMembers(v, physical, tun)
		k := rootjournal.AndroidTetherBPFDownstreamIO(v.name, members...)
		b, e := rootjournal.NewTetherBPFPause(k, path, v.name, members...)
		if e == nil && b != nil {
			p.bpf = append(p.bpf, androidPreparedTetherBPF{v, path, b})
		}
	}
	log.Print("V4_PUBLIC_ANDROID_TETHER_PLATFORM_PREPARED")
}
func RunAndroidRootClient(args []string) error {
	path := platformShareArg(args, "--android-tether-snapshot")
	if os.Geteuid() != 0 || !androidTetherSnapshotPath.MatchString(path) {
		return Run("client", args)
	}
	if e := recoverAndroidPlatformSharing(); e != nil {
		log.Print("V4_PUBLIC_ANDROID_TETHER_PLATFORM_NETD_UNAVAILABLE")
		return Run("client", args)
	}
	early := newAndroidTetherPlatform(path)
	if early == nil {
		return Run("client", args)
	}
	androidEarlySharing = early
	if s, e := readAndroidTetherSnapshot(path); e == nil && s.enabled {
		early.prepare(s, platformShareArg(args, "--raw-interface"), platformShareArg(args, "--tun-name"))
	}
	e := Run("client", args)
	early.releaseUnclaimedBPF()
	e = errors.Join(e, early.hal.Stop(true), early.releaseForward())
	androidEarlySharing = nil
	return e
}
