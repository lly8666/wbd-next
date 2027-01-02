//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"flag"
	"fmt"
	"log"
	"net/netip"
	"path/filepath"
	"runtime"
	"sort"
	"strconv"
	"strings"
	"time"

	"github.com/lly8666/wobuzhidao/internal/realityfront"
)

type androidRootOptions struct {
	handle                                uint64
	uid                                   int
	groupText, exclusionsText, directText string
	all, systemDefault                    bool
	group, exclusions                     []int
	direct                                []string
	countryIPv4File                       string
	tetherSnapshot string
	systemLocalDNSText                    string
	systemLocalDNS                        []netip.Addr
	stockDNSText string
	stockDNS []netip.Addr
	managedDNS                            androidManagedDNSOptions
}

func (a *androidRootOptions) register(flags *flag.FlagSet, role string) {
	if runtime.GOOS != "android" || role != "client" {
		return
	}
	flags.Uint64Var(&a.handle, "android-network-handle", 0, "Android client: selected physical Network handle")
	flags.IntVar(&a.uid, "android-route-uid", 0, "Android: route only this installed application UID")
	flags.StringVar(&a.groupText, "android-route-uids", "", "Android: comma-separated ordinary application UIDs")
	flags.BoolVar(&a.all, "android-route-all-apps", false, "Android: route ordinary applications except explicit owner/manager exclusions")
	flags.BoolVar(&a.systemDefault, "android-root-system-tun", false, "Android Root: own the device default IPv4 network using the existing TUN")
	flags.StringVar(&a.exclusionsText, "android-route-exclude-appids", "", "Android: comma-separated excluded application IDs")
	flags.StringVar(&a.directText, "android-direct-cidrs", "", "Android: comma-separated IPv4 prefixes outside the owned app route")
	flags.StringVar(&a.countryIPv4File, "android-cn-ipv4-file", "", "Android: opt-in packaged APNIC CN IPv4 snapshot for owned application direct routes")
	flags.StringVar(&a.systemLocalDNSText, "android-system-local-dns", "", "Android launcher: selected Network on-link IPv4 resolver snapshot, not a DNS override")
	flags.StringVar(&a.stockDNSText, "android-stock-tether-dns-ipv4", "", "Android launcher: selected Network IPv4 DNS for validating stock tether DNS replies")
	flags.StringVar(&a.tetherSnapshot, "android-tether-snapshot", "", "Android: private foreground service Wi-Fi/USB scope snapshot")
	a.managedDNS.register(flags)
}

func parseAndroidRootIDs(raw string, min, max, count int) ([]int, error) {
	if raw == "" {
		return nil, nil
	}
	text := strings.Split(raw, ",")
	if len(text) > count {
		return nil, fmt.Errorf("too many Android application IDs")
	}
	out := make([]int, 0, len(text))
	for _, part := range text {
		n, err := strconv.Atoi(part)
		if err != nil || n < min || n > max || strconv.Itoa(n) != part {
			return nil, fmt.Errorf("invalid Android application ID")
		}
		out = append(out, n)
	}
	sort.Ints(out)
	for i := 1; i < len(out); i++ {
		if out[i] == out[i-1] {
			return nil, fmt.Errorf("duplicate Android application ID")
		}
	}
	return out, nil
}

func (a *androidRootOptions) validate() error {
	var err error
	a.group, err = parseAndroidRootIDs(a.groupText, 10000, 1999999, 16)
	if err != nil {
		return err
	}
	a.exclusions, err = parseAndroidRootIDs(a.exclusionsText, 10000, 19999, 32)
	if err != nil {
		return err
	}
	if a.directText != "" {
		a.direct = strings.Split(a.directText, ",")
	}
	if a.uid != 0 && (a.uid < 10000 || a.uid > 1999999) {
		return fmt.Errorf("Android single UID must be an ordinary application")
	}
	if len(a.group) == 1 || a.uid != 0 && len(a.group) != 0 || a.all && (a.uid != 0 || len(a.group) != 0) {
		return fmt.Errorf("Android single, group, and all application routes are mutually exclusive")
	}
	if a.all && len(a.exclusions) == 0 || !a.all && len(a.exclusions) != 0 {
		return fmt.Errorf("Android application ID exclusions require an all-app route and may not be empty")
	}
    if a.tetherSnapshot!="" && !a.all {
        return fmt.Errorf("Android tether snapshot requires an explicit all-app carrier scope")
    }
	if a.systemDefault && !a.all {
		return fmt.Errorf("Android Root system TUN requires the existing all-app owner")
	}
	if a.enabled() && a.handle == 0 {
		return fmt.Errorf("Android app routing requires a selected physical Network handle")
	}
	a.systemLocalDNS, err = parseAndroidSystemLocalDNS(a.systemLocalDNSText)
	if err != nil {
		return err
	}
	if len(a.systemLocalDNS) != 0 && a.systemDefault {
		return fmt.Errorf("Android Root system TUN does not use app-only DNS route exceptions")
	}
	if len(a.systemLocalDNS) != 0 && !a.enabled() {
		return fmt.Errorf("Android local DNS requires an owned application scope")
	}
	if a.countryIPv4File != "" && (!a.enabled() || !filepath.IsAbs(a.countryIPv4File) || filepath.Clean(a.countryIPv4File) != a.countryIPv4File) {
		return fmt.Errorf("Android country IPv4 snapshot requires an owned application scope and canonical absolute path")
	}
	if !a.enabled() && len(a.direct) != 0 {
		return fmt.Errorf("Android direct prefixes require an app routing scope")
	}
	a.stockDNS, err = parseAndroidSystemLocalDNS(a.stockDNSText)
	if err != nil { return err }
	if len(a.stockDNS) != 0 && !a.managedDNS.system {
		return fmt.Errorf("Android stock DNS reply snapshot requires system DNS ownership")
	}
	return a.managedDNS.validate(a)
}

func (a androidRootOptions) enabled() bool { return a.uid != 0 || len(a.group) != 0 || a.all }

// Fixed stage evidence for the user-exported safe report, not an OS probe.
func androidPostAuthLine(phase, outcome string, elapsed time.Duration) (string, bool) {
	switch phase {
	case "NATIVE_LEASE_BIND", "NATIVE_SHARED_TUN", "NATIVE_SYSTEM_TUN", "NATIVE_MTU", "NATIVE_RAW_RX",
		"NATIVE_KERNEL_TUN", "NATIVE_VIRTUAL_CARRIER", "NATIVE_OPTIONS", "NATIVE_LOOP", "GAME_COLD_LANE",
		"COLD_RTO_STOP", "DATA_HANDOFF", "REMOTE_PROOF", "UID_PRECHECK", "UID_APPLY":
	default:
		return "", false
	}
	switch outcome {
	case "begin":
		elapsed = 0
	case "ok", "fail":
		elapsed = min(max(elapsed, 0), 10*time.Minute)
	default:
		return "", false
	}
	return fmt.Sprintf("V4_PUBLIC_ANDROID_POSTAUTH_STAGE role=client phase=%s outcome=%s elapsed_ms=%d",
		phase, outcome, elapsed.Milliseconds()), true
}

func (a androidRootOptions) postAuthTrace() realityfront.V4ClientPostAuthTrace {
	if runtime.GOOS != "android" || !a.enabled() {
		return nil
	}
	return emitAndroidProductPostAuth
}

func emitAndroidProductPostAuth(phase, outcome string, elapsed time.Duration) {
	if line, ok := androidPostAuthLine(phase, outcome, elapsed); ok {
		log.Print(line)
	}
}
