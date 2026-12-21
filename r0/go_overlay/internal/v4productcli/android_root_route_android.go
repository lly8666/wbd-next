//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"bufio"
	"bytes"
	"errors"
	"fmt"
	"log"
	"net"
	"net/netip"
	"os"
	"os/exec"
	"strconv"
	"strings"
	"sync"

	"github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
	"github.com/lly8666/wobuzhidao/internal/v4productcli/dnsnative"
)

const androidOwnedRouteJournal = "/data/local/tmp/wbd-next-root/route-journal.json"
const androidOwnedTetherJournal = "/data/local/tmp/wbd-next-root/tether-journal.json"

func androidOwnedIP(args ...string) (string, error) {
	if len(args) == 1 && args[0] == rootjournal.IPv6GuardList {
		cmd := exec.Command("ip6tables", "-w", "2", "-t", "filter", "-S", "OUTPUT")
		cmd.Env = append(os.Environ(), "LC_ALL=C")
		out, err := cmd.CombinedOutput()
		if err != nil {
			return "", fmt.Errorf("ip6tables OUTPUT readback: %w (%s)", err, strings.TrimSpace(string(out)))
		}
		return string(out), nil
	}
	if len(args) == 2 && args[0] == rootjournal.IPv6GuardBatch {
		cmd := exec.Command("ip6tables-restore", "-w", "2", "-n")
		cmd.Env = append(os.Environ(), "LC_ALL=C")
		cmd.Stdin = strings.NewReader(args[1])
		out, err := cmd.CombinedOutput()
		if err != nil {
			return "", fmt.Errorf("ip6tables owned OUTPUT transaction: %w (%s)", err, strings.TrimSpace(string(out)))
		}
		return "", nil
	}
	command := exec.Command("ip", args...)
	command.Env = append(os.Environ(), "LC_ALL=C")
	output, err := command.CombinedOutput()
	// Stock iproute2 versions disagree on whether an empty private table exists.
	// Only accept the exact absent-table diagnostic for the exact owned query.
	if err != nil && len(args) == 5 && args[0] == "-4" && args[1] == "route" && args[2] == "show" && args[3] == "table" && args[4] == strconv.Itoa(rootjournal.Table) &&
		strings.Contains(string(output), "FIB table does not exist") {
		return "", nil
	}
	if err != nil {
		return "", fmt.Errorf("Android owned ip %q: %w (%s)", args, err, strings.TrimSpace(string(output)))
	}
	return string(output), nil
}

func androidOwnedIPBatch(commands [][]string) error {
	if len(commands) == 0 {
		return nil
	}
	family := commands[0][0]
	if family != "-4" && family != "-6" {
		return fmt.Errorf("invalid Android route batch family")
	}
	var input bytes.Buffer
	for _, args := range commands {
		if len(args) < 2 || args[0] != family {
			return fmt.Errorf("mixed Android route batch family")
		}
		input.WriteString(strings.Join(args[1:], " "))
		input.WriteByte('\n')
	}
	cmd := exec.Command("ip", family, "-batch", "-")
	cmd.Stdin = &input
	data, err := cmd.CombinedOutput()
	if err != nil {
		return fmt.Errorf("Android owned ip batch: %w (%s)", err, strings.TrimSpace(string(data)))
	}
	return nil
}

func androidRootRecover() error {
	if os.Geteuid() != 0 {
		return fmt.Errorf("Android route recovery requires an already authorized root session")
	}
    if err:=recoverAndroidLiveTether();err!=nil{return err}
    if err:=recoverAndroidPlatformSharing();err!=nil{return err}
	if err := rootjournal.RecoverSystemDNS(androidOwnedIP, androidOwnedDNSFirewall, androidOwnedRouteJournal); err != nil {
		return err
	}
	if err := rootjournal.RecoverManagedDNS(androidOwnedIP, androidOwnedDNSFirewall, androidOwnedRouteJournal); err != nil {
		return err
	}
	if err := rootjournal.RecoverTether(androidOwnedIP, androidOwnedDNSFirewall, androidOwnedTetherJournal, androidOwnedIPBatch); err != nil {
		return err
	}
	recovered, err := rootjournal.RecoverOwned(androidOwnedIP, androidOwnedRouteJournal, androidOwnedIPBatch)
	if err == nil {
		log.Printf("V4_PUBLIC_ANDROID_RESTORE_ROUTE_CLEARED role=client")
	}
	err = errors.Join(err, recoverAndroidCarrierRST())
	if err == nil {
		log.Printf("V4_PUBLIC_ANDROID_OWNED_ROOT_RECOVERED recovered=%t", recovered)
		log.Printf("V4_PUBLIC_ANDROID_RESTORE_NATIVE_KERNEL_CLEARED role=client")
	}
	return err
}

type androidOwnedRoute struct {
	mu            sync.Mutex
	identity      string
	stop          func() error
	hasDNS        bool
	hasManagedDNS bool
	hasCN         bool
}

func (r *androidOwnedRoute) close() error {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.closeLocked()
}

func (r *androidOwnedRoute) closeLocked() error {
	if r.stop == nil {
		return nil
	}
	if err := r.stop(); err != nil {
		return err
	}
	r.stop = nil
	r.identity = ""
	if r.hasDNS {
		log.Printf("V4_PUBLIC_ANDROID_LOCAL_DNS_ROUTE_REMOVED")
		r.hasDNS = false
	}
	if r.hasManagedDNS {
		log.Printf("V4_PUBLIC_ANDROID_MANAGED_DNS_REMOVED")
		r.hasManagedDNS = false
	}
	if r.hasCN {
		log.Printf("V4_PUBLIC_ANDROID_CN_IPV4_DIRECT_REMOVED")
		r.hasCN = false
	}
	log.Printf("V4_PUBLIC_ANDROID_IPV6_EGRESS_GUARD_REMOVED kernel_readback=1")
	log.Printf("V4_PUBLIC_ANDROID_UID_ROUTE_REMOVED")
	return nil
}

func activateAndroidRootRoute(c config, tun *ownedTun, index uint32) (retErr error) {
	o := c.androidRoot
	if !o.enabled() {
		return nil
	}
	trace := o.postAuthTrace()
	end := trace.Begin("UID_PRECHECK")
	defer func() { end(retErr) }()
	if os.Geteuid() != 0 {
		return fmt.Errorf("Android app routing requires an already authorized root session")
	}
	actual, err := androidReadOwnedTunIPv4(tun.name)
	if err != nil {
		return err
	}
	if actual.String() != tun.cidr {
		return fmt.Errorf("Android selected app route requires the authenticated owned TUN /32")
	}
	link, err := net.InterfaceByName(c.rawInterface)
	if err != nil {
		return err
	}
	if link.Index <= 0 || uint32(link.Index) != index || link.Flags&net.FlagUp == 0 || !c.localIP.IsValid() || !c.peerIP.IsValid() {
		return fmt.Errorf("Android selected physical interface no longer owns the authenticated path")
	}
	addrs, err := link.Addrs()
	if err != nil {
		return err
	}
	found := false
	for _, value := range addrs {
		p, e := netip.ParsePrefix(value.String())
		if e == nil && p.Addr().Unmap() == c.localIP {
			found = true
			break
		}
	}
	if !found {
		return fmt.Errorf("Android selected physical address changed before route activation")
	}
	direct, countryID, err := androidCountryDirect(o.countryIPv4File, o.direct, c.peerIP)
	if err != nil {
		return err
	}
	localDNS, dnsErr := selectedAndroidLocalDNS(c, link, addrs, tun.name)
	identity := fmt.Sprintf("%d/%d/%s/%s/%s/%v/%s/%v/%t", o.handle, index, c.localIP, c.peerIP, actual, localDNS, countryID, o.managedDNS, o.systemDefault)
	route := &tun.androidRoute
	route.mu.Lock()
	defer route.mu.Unlock()
	if route.identity == identity && route.stop != nil {
		return nil
	}
	if err := route.closeLocked(); err != nil {
		return err
	}
    if err:=recoverAndroidLiveTether();err!=nil{return err}
	if err := rootjournal.RecoverSystemDNS(androidOwnedIP, androidOwnedDNSFirewall, androidOwnedRouteJournal); err != nil {
		return err
	}
	if err := rootjournal.RecoverManagedDNS(androidOwnedIP, androidOwnedDNSFirewall, androidOwnedRouteJournal); err != nil {
		return err
	}
	var dnsPhysicalSource netip.Addr
	if o.managedDNS.system && o.managedDNS.physical.IsValid() {
		dnsPhysicalSource = androidManagedDNSPhysicalSource(o.handle, o.managedDNS.physical)
	}
	peer4, peer6 := "", ""
	if c.peerIP.Is4() {
		peer4 = c.peerIP.String()
	} else {
		peer6 = c.peerIP.String()
	}
	// Each existing transaction includes effective route/UID readback.
	// The trace does not issue extra ip commands or change the transaction.
	end(nil)
	end = trace.Begin("UID_APPLY")
	var stop func() error
	var managedScope func(int) (rootjournal.ManagedDNSScope, error)
	var mode string
	var dnsScopes int
	var dnsActive bool
	switch {
	case o.all:
		plan := rootjournal.AllAppPlan{
			SystemDefault: o.systemDefault, ExcludedAppIDs: o.exclusions, Tun: tun.name, Lease: actual.String(), ServerIP: peer4, ServerIPv6: peer6,
			DirectCIDRs: direct, Underlay: c.rawInterface, NetworkHandle: o.handle, IfIndex: link.Index, LocalDNS: localDNS, BlockIPv6Egress: true, AppFamily: &rootjournal.AppFamilyPlan{DNS6: o.managedDNS.dns6},
		}
		if localDNS != nil {
			dnsScopes = plan.LocalDNSUIDRangeCount()
		}
		session, e := rootjournal.NewAllApps(androidOwnedIP, androidOwnedRouteJournal, plan, androidOwnedIPBatch)
		if e != nil {
			return e
		}
		stop, managedScope = session.Stop, session.ManagedDNSScope
		dnsActive = session.LocalDNSApplied()
		mode = "all_apps"
	case len(o.group) > 0:
		session, e := rootjournal.NewGroup(androidOwnedIP, androidOwnedRouteJournal, rootjournal.GroupPlan{
			UIDs: o.group, Tun: tun.name, Lease: actual.String(), ServerIP: peer4,
			DirectCIDRs: direct, Underlay: c.rawInterface, NetworkHandle: o.handle, IfIndex: link.Index, LocalDNS: localDNS, BlockIPv6Egress: true, AppFamily: &rootjournal.AppFamilyPlan{DNS6: o.managedDNS.dns6},
		}, androidOwnedIPBatch)
		if e != nil {
			return e
		}
		stop, managedScope = session.Stop, session.ManagedDNSScope
		dnsActive = session.LocalDNSApplied()
		mode = "group"
		dnsScopes = len(o.group)
	default:
		session, e := rootjournal.New(androidOwnedIP, androidOwnedRouteJournal, rootjournal.Plan{
			UID: o.uid, Tun: tun.name, Lease: actual.String(), ServerIP: peer4,
			DirectCIDRs: direct, Underlay: c.rawInterface, NetworkHandle: o.handle, IfIndex: link.Index, LocalDNS: localDNS, BlockIPv6Egress: true, AppFamily: &rootjournal.AppFamilyPlan{DNS6: o.managedDNS.dns6},
		}, androidOwnedIPBatch)
		if e != nil {
			return e
		}
		stop, managedScope = session.Stop, session.ManagedDNSScope
		dnsActive = session.LocalDNSApplied()
		mode = "single"
		dnsScopes = 1
	}
    var sharedResolver *dnsnative.Resolver
	if o.managedDNS.active() {
		var scope rootjournal.ManagedDNSScope
		if !o.managedDNS.system {
			var e error
			scope, e = managedScope(o.managedDNS.user)
			if e != nil {
				return errors.Join(e, stop())
			}
		}
		stopManaged, e := startAndroidManagedDNS(c, tun, actual, scope, dnsPhysicalSource, &sharedResolver)
		if e != nil {
			return errors.Join(e, stop())
		}
		stopUID := stop
		stop = func() error {
			if e := stopManaged(); e != nil {
				return e
			}
			return stopUID()
		}
		log.Printf("V4_PUBLIC_ANDROID_MANAGED_DNS_READY family=ipv4 mode=%s", o.managedDNS.mode)
	}
	if c.tetherInterface != "" {
		owner, e := startAndroidOwnedTether(c, tun.name, actual, direct)
		if e != nil {
			return errors.Join(e, stop())
		}
		stopPrevious := stop
		stop = func() error {
			e := owner.Stop()
			if e != nil {
				return errors.Join(e, stopPrevious())
			}
			return stopPrevious()
		}
		log.Printf("V4_PUBLIC_ANDROID_TETHER_READY family=ipv4 kernel_readback=1")
	}
    if live:=startAndroidLiveTether(c,tun.name,actual,direct,sharedResolver);live!=nil{
        previous:=stop
        stop=func()error{return errors.Join(live(),previous())}
    }
	route.identity, route.stop, route.hasDNS, route.hasManagedDNS, route.hasCN = identity, stop, dnsActive, o.managedDNS.active(), countryID != ""
	if route.hasCN {
		log.Printf("V4_PUBLIC_ANDROID_CN_IPV4_DIRECT_APPLIED family=ipv4 direct_prefixes=%d kernel_readback=1", len(direct))
	}
	if dnsActive {
		n := len(localDNS.Resolvers)
		log.Printf("V4_PUBLIC_ANDROID_LOCAL_DNS_ROUTE_APPLIED family=ipv4 resolvers=%d uid_ranges=%d udp_rules=%d tcp_rules=%d kernel_readback=1", n, dnsScopes, n*dnsScopes, n*dnsScopes)
	} else if len(o.systemLocalDNS) != 0 {
		reason := "kernel_policy_unavailable"
		if dnsErr != nil {
			reason = "network_snapshot_unavailable"
		} else if localDNS == nil {
			reason = "no_verified_onlink"
		}
		log.Printf("V4_PUBLIC_ANDROID_LOCAL_DNS_ROUTE_UNAVAILABLE reason=%s", reason)
	}
	log.Printf("V4_PUBLIC_ANDROID_IPV6_EGRESS_GUARD_READY scope=%s kernel_readback=1", mode)
	if o.systemDefault {
		log.Print("V4_PUBLIC_ANDROID_SYSTEM_TUN_READY")
	}
	log.Printf("V4_PUBLIC_ANDROID_UID_ROUTE_INSTALLED mode=%s table=%d lease=%s physical_ifindex=%d network_handle=%d",
		mode, rootjournal.Table, actual, link.Index, o.handle)
	return nil
}

func androidReadOwnedTunIPv4(name string) (netip.Prefix, error) {
	iface, err := net.InterfaceByName(name)
	if err != nil {
		return netip.Prefix{}, err
	}
	addresses, err := iface.Addrs()
	if err != nil {
		return netip.Prefix{}, err
	}
	var selected netip.Prefix
	for _, row := range addresses {
		ip, e := netip.ParsePrefix(row.String())
		if e != nil || !ip.Addr().Is4() {
			continue
		}
		if ip.Bits() != 32 || selected.IsValid() {
			return netip.Prefix{}, fmt.Errorf("owned Android TUN must have exactly one IPv4 /32")
		}
		selected = ip
	}
	if !selected.IsValid() {
		return netip.Prefix{}, fmt.Errorf("owned Android TUN has no IPv4 lease")
	}
	return selected, nil
}

func androidReadOwnedTunMTU(name string) (int, error) {
	iface, err := net.InterfaceByName(name)
	if err != nil {
		return 0, err
	}
	if iface.Index <= 0 || iface.MTU < 576 {
		return 0, fmt.Errorf("owned Android TUN device/MTU not applied")
	}
	return iface.MTU, nil
}

func androidCheckOwnedTunQueue(name string, want int) error {
	f, err := os.Open("/sys/class/net/" + name + "/tx_queue_len")
	if err != nil {
		return err
	}
	defer f.Close()
	lines := bufio.NewScanner(f)
	if !lines.Scan() {
		if err := lines.Err(); err != nil {
			return err
		}
		return fmt.Errorf("Android owned TUN queue readback empty")
	}
	actual, err := strconv.Atoi(strings.TrimSpace(lines.Text()))
	if err != nil || actual != want {
		return fmt.Errorf("Android owned TUN queue differs: requested=%d actual=%d", want, actual)
	}
	return nil
}
