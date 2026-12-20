//go:build linux

package rootjournal

import (
	"errors"
	"fmt"
	"strconv"
	"strings"
)

const SystemTunPriority = 21990

// This is ahead of Android's implicit network selection, but after its
// explicit, protected, local-network and VPN policy. Only local-origin
// default sockets are in scope; forwarded hotspot/USB traffic is not.
const systemTunMarkMask = 0x30000 // Android explicitlySelected | protectedFromVpn

type systemTunRule struct {
	family, prefix string
	priority       int
}

var ownedSystemTunRules = [...]systemTunRule{
	{"-4", "", SystemTunPriority},
	{"-6", "2000::/3", SystemTunPriority},
	{"-6", "fc00::/7", SystemTunPriority + 1},
}

func (r systemTunRule) args(action string) []string {
	args := []string{r.family, "rule", action, "pref", strconv.Itoa(r.priority), "fwmark", "0x0/0x30000", "iif", "lo"}
	if r.family == "-4" {
		return append(args, "lookup", strconv.Itoa(Table))
	}
	// The TUN's inner data is IPv4 only. Preserve link-local discovery
	// and multicast, and fail IPv6 Internet/ULA quickly, not via the TUN.
	return append(args, "to", r.prefix, "type", "unreachable")
}

func exactSystemTunRule(fields []string, r systemTunRule) bool {
	seen := map[string]string{}
	for i := 1; i < len(fields); {
		key := fields[i]
		if key == "unreachable" {
			if _, ok := seen["action"]; ok {
				return false
			}
			seen["action"] = key
			i++
			continue
		}
		if key == "lookup" {
			key = "table"
		}
		if i+1 >= len(fields) {
			return false
		}
		if _, ok := seen[key]; ok {
			return false
		}
		switch key {
		case "from", "to", "fwmark", "iif", "table":
		default:
			return false
		}
		seen[key] = fields[i+1]
		i += 2
	}
	mark, mask, ok := strings.Cut(seen["fwmark"], "/")
	m, me := strconv.ParseUint(mark, 0, 32)
	mm, mme := strconv.ParseUint(mask, 0, 32)
	if !ok || me != nil || mme != nil || m != 0 || mm != systemTunMarkMask || seen["iif"] != "lo" || seen["from"] != "all" {
		return false
	}
	if r.family == "-4" {
		return seen["table"] == strconv.Itoa(Table) && seen["action"] == "" && (seen["to"] == "" || seen["to"] == "all")
	}
	return seen["to"] == r.prefix && seen["table"] == "" && seen["action"] == "unreachable"
}

func systemTunRuleState(run Runner, v4 string) ([]bool, error) {
	v6, e := run("-6", "rule", "show")
	if e != nil {
		return nil, e
	}
	present := make([]bool, len(ownedSystemTunRules))
	for family, out := range map[string]string{"-4": v4, "-6": v6} {
		for _, line := range strings.Split(out, "\n") {
			fields := strings.Fields(line)
			if len(fields) == 0 {
				continue
			}
			priority, e := strconv.Atoi(strings.TrimSuffix(fields[0], ":"))
			if e != nil {
				return nil, fmt.Errorf("invalid system TUN policy priority")
			}
			usesTable := false
			for i := 1; i+1 < len(fields); i++ {
				if (fields[i] == "lookup" || fields[i] == "table") && fields[i+1] == strconv.Itoa(Table) {
					usesTable = true
				}
			}
			index := -1
			for i, r := range ownedSystemTunRules {
				if family == r.family && r.priority == priority {
					index = i
					break
				}
			}
			if index < 0 {
				if usesTable {
					return nil, errors.New("foreign lookup in the system TUN table")
				}
				continue
			}
			if present[index] || !exactSystemTunRule(fields, ownedSystemTunRules[index]) {
				return nil, errors.New("system TUN priority is owned by another rule")
			}
			present[index] = true
		}
	}
	return present, nil
}

func changeSystemTunRules(run Runner, action string, present []bool) error {
	switch action {
	case "add":
		for _, r := range ownedSystemTunRules {
			if _, e := run(r.args("add")...); e != nil {
				return e
			}
		}
	case "del":
		if len(present) != len(ownedSystemTunRules) {
			return errors.New("invalid owned system TUN readback")
		}
		for i := len(present) - 1; i >= 0; i-- {
			if present[i] {
				if _, e := run(ownedSystemTunRules[i].args("del")...); e != nil {
					return e
				}
			}
		}
	default:
		return errors.New("invalid system TUN rule operation")
	}
	return nil
}
