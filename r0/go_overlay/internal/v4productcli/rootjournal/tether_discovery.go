package rootjournal

import (
	"fmt"
	"regexp"
	"sort"
	"strings"
)

// AndroidTetherLink is reported as TetheredState with a compatible
// Wi-Fi/USB type by Android's own active configuration. It carries no
// station identity, addresses, DNS contents or guessed interface names.
type AndroidTetherLink struct {
	Name string
	Kind int
}

var tetheredStateRow = regexp.MustCompile(`^([A-Za-z0-9_.-]{1,15}) - TetheredState - lastError = 0$`)

// AndroidTetherLinks accepts the Android Tethering dump sections, not
// ip link naming conventions. Missing/unknown reports do not authorize
// any takeover. The caller must also re-read the actual ifindex and subnet.
func AndroidTetherLinks(dump string) ([]AndroidTetherLink, error) {
	const config = "Configuration:"
	const state = "Tether state:"
	if len(dump) > 256*1024 {
		return nil, fmt.Errorf("Android tether status too large")
	}
	kinds := map[string]int{
		"tetherableWifiRegexs":      0,
		"tetherableUsbRegexs":       1,
		"tetherableNcmRegexs":       4,
		"tetherableWifiP2pRegexs":   -1,
		"tetherableBluetoothRegexs": -1,
		"tetherableWigigRegexs":     -1,
	}
	patterns := map[string][]*regexp.Regexp{}
	active := map[string]bool{}
	seenConfig, seenState := false, false
	section := ""
	indent := 0
	for _, raw := range strings.Split(dump, "\n") {
		line := strings.TrimSpace(raw)
		if line == "" {
			continue
		}
		level := len(raw) - len(strings.TrimLeft(raw, " \t"))
		switch line {
		case config:
			if seenConfig {
				return nil, fmt.Errorf("duplicate Android tether configuration")
			}
			section, indent, seenConfig = config, level, true
			continue
		case state:
			if seenState {
				return nil, fmt.Errorf("duplicate Android tether state")
			}
			section, indent, seenState = state, level, true
			continue
		}
		if level <= indent {
			section = ""
			continue
		}
		switch section {
		case config:
			key, value, ok := strings.Cut(line, ": ")
			if !ok {
				continue
			}
			if _, ok = kinds[key]; !ok {
				continue
			}
			if _, ok = patterns[key]; ok {
				return nil, fmt.Errorf("duplicate Android tether interface type")
			}
			patterns[key] = nil
			if value == "null" || value == "[]" {
				continue
			}
			if len(value) < 3 || len(value) > 1024 || value[0] != '[' || value[len(value)-1] != ']' {
				return nil, fmt.Errorf("unknown Android tether interface type format")
			}
			for _, item := range strings.Split(value[1:len(value)-1], ", ") {
				if len(item) == 0 || len(item) > 128 {
					return nil, fmt.Errorf("invalid Android tether interface matcher")
				}
				re, e := regexp.Compile("^(?:" + item + ")$")
				if e != nil {
					return nil, fmt.Errorf("unsupported Android tether interface matcher")
				}
				patterns[key] = append(patterns[key], re)
			}
		case state:
			if m := tetheredStateRow.FindStringSubmatch(line); m != nil {
				if active[m[1]] {
					return nil, fmt.Errorf("duplicate active Android tether interface")
				}
				active[m[1]] = true
			}
		}
	}
	if !seenState || !seenConfig || len(patterns) == 0 {
		return nil, fmt.Errorf("Android tether state is not observable")
	}
	out := make([]AndroidTetherLink, 0, 4)
	for iface := range active {
		wifi, usb, ncm, other := false, false, false, false
		for key, set := range patterns {
			for _, re := range set {
				if !re.MatchString(iface) {
					continue
				}
				switch kinds[key] {
				case 0:
					wifi = true
				case 1:
					usb = true
				case 4:
					ncm = true
				default:
					other = true
				}
			}
		}
		switch {
		case other || wifi && (usb || ncm):
			continue
		case wifi:
			out = append(out, AndroidTetherLink{iface, 0})
		case usb:
			out = append(out, AndroidTetherLink{iface, 1})
		case ncm:
			out = append(out, AndroidTetherLink{iface, 4})
		}
	}
	sort.Slice(out, func(i, j int) bool { return out[i].Name < out[j].Name })
	if len(out) > 4 {
		return nil, fmt.Errorf("too many Android tether interfaces")
	}
	return out, nil
}
