//go:build linux

package rootjournal

import (
	"errors"
	"strings"
	"testing"
)

const stockSystemTunV4 = "0: from all lookup local\n21990: from all fwmark 0x0/0x30000 iif lo lookup 19842\n22000: from all fwmark 0x65/0x1ffff lookup 1016\n"
const stockSystemTunV6 = "0: from all lookup local\n21990: from all to 2000::/3 fwmark 0x0/0x30000 iif lo unreachable\n21991: from all to fc00::/7 fwmark 0x0/0x30000 iif lo unreachable\n22000: from all fwmark 0x65/0x1ffff lookup 1016\n"

func TestSystemTunReadbackRequiresExactDefaultSelectors(t *testing.T) {
	show := func(v6 string) Runner {
		return func(args ...string) (string, error) {
			if strings.Join(args, " ") != "-6 rule show" {
				return "", errors.New("wrong family")
			}
			return v6, nil
		}
	}
	if have, e := systemTunRuleState(show(stockSystemTunV6), stockSystemTunV4); e != nil || len(have) != 3 || !allRules(have) {
		t.Fatalf("readback %v %v", have, e)
	}
	v6Changed := strings.Replace(stockSystemTunV6, "fc00::/7", "ff00::/8", 1)
	if _, e := systemTunRuleState(show(v6Changed), stockSystemTunV4); e == nil {
		t.Fatal("accepted foreign IPv6 rule")
	}
	v4Changed := strings.Replace(stockSystemTunV4, "0x30000", "0x10000", 1)
	if _, e := systemTunRuleState(show(stockSystemTunV6), v4Changed); e == nil {
		t.Fatal("accepted rule that also affects protected sockets")
	}
	if _, e := systemTunRuleState(show(stockSystemTunV6), stockSystemTunV4+"18000: from all lookup 19842\n"); e == nil {
		t.Fatal("accepted foreign table owner")
	}
}

func TestSystemTunPartialCleanupNeverSynthesizesBroadRules(t *testing.T) {
	var use []string
	runner := func(a ...string) (string, error) { use = append(use, strings.Join(a, " ")); return "", nil }
	if e := changeSystemTunRules(runner, "add", nil); e != nil || len(use) != 3 {
		t.Fatalf("install %v %v", use, e)
	}
	for _, rule := range use {
		if !strings.Contains(rule, "fwmark 0x0/0x30000 iif lo") {
			t.Fatal(rule)
		}
	}
	use = nil
	if e := changeSystemTunRules(runner, "del", []bool{false, true, false}); e != nil || len(use) != 1 || !strings.Contains(use[0], "to 2000::/3 type unreachable") {
		t.Fatalf("cleanup %v %v", use, e)
	}
}
