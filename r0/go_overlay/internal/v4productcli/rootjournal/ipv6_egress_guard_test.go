package rootjournal

import (
	"errors"
	"os"
	"slices"
	"strings"
	"testing"
)

type guardRunner struct {
	ip     *fakeIP
	rows   []string
	refuse bool
}

func (f *guardRunner) run(args ...string) (string, error) {
	switch args[0] {
	case IPv6GuardList:
		return "-P OUTPUT ACCEPT\n" + strings.Join(f.rows, "\n"), nil
	case IPv6GuardBatch:
		if f.refuse {
			return "", errors.New("unsupported owner rule")
		}
		if !strings.HasPrefix(args[1], "*filter\n") || !strings.HasSuffix(args[1], "COMMIT\n") {
			return "", errors.New("expected one filter transaction")
		}
		for _, row := range strings.Split(args[1], "\n") {
			if rule, ok := strings.CutPrefix(row, "-I OUTPUT 1 "); ok {
				f.rows = append([]string{"-A OUTPUT " + rule}, f.rows...)
			}
			if rule, ok := strings.CutPrefix(row, "-D OUTPUT "); ok {
				i := slices.Index(f.rows, "-A OUTPUT "+rule)
				if i < 0 {
					return "", errors.New("refused non-exact deletion")
				}
				f.rows = slices.Delete(f.rows, i, i+1)
			}
		}
		return "", nil
	default:
		return f.ip.run(args...)
	}
}

func TestIPv6GuardJournalInstallRecoverAndStop(t *testing.T) {
	ip, path, plan := fixture(t)
	plan.BlockIPv6Egress = true
	const other = "-A OUTPUT -j ACCEPT"
	f := &guardRunner{ip: ip, rows: []string{other}}
	owner, err := New(f.run, path, plan)
	if err != nil || len(f.rows) != 2 || f.rows[1] != other || !ip.rule {
		t.Fatalf("failed active guard: %v %v", err, f.rows)
	}
	active := f.rows[0]
	raw, err := os.ReadFile(path)
	if err != nil || !strings.Contains(string(raw), `"block_ipv6_egress":true`) {
		t.Fatalf("no durable guard ownership: %v", err)
	}
	// Rules persist across an unclean stop, but the kernel releases the lock.
	if err := owner.lock.Close(); err != nil {
		t.Fatal(err)
	}
	ok, err := RecoverOwned(f.run, path)
	if !ok || err != nil || !slices.Equal(f.rows, []string{other}) || ip.rule {
		t.Fatalf("crash recovery did not remove exact owner: %v %v %v", ok, err, f.rows)
	}
	owner, err = New(f.run, path, plan)
	if err != nil || len(f.rows) != 2 || f.rows[0] == active {
		t.Fatalf("did not start new exact generation: %v %v", err, f.rows)
	}
	if err := owner.Stop(); err != nil || !slices.Equal(f.rows, []string{other}) {
		t.Fatalf("Stop did not preserve all unrelated rows: %v %v", err, f.rows)
	}
	f.refuse = true
	if _, err := New(f.run, path, plan); err == nil || ip.route || ip.rule ||
		!slices.Equal(f.rows, []string{other}) {
		t.Fatalf("unsupported guard published UID routing: %v %v", err, f.rows)
	}
}

func TestIPv6GuardExactHeadAndExclusions(t *testing.T) {
	const nonce = "123e4567e89b12d3a456426614174000"
	const other = "-A OUTPUT -j ACCEPT"
	ranges := (AllAppPlan{ExcludedAppIDs: []int{10101, 10103}}).dnsRanges()
	f := &guardRunner{rows: []string{other}}
	if err := changeIPv6Guard(f.run, true, nonce, ranges, "add"); err != nil {
		t.Fatal(err)
	}
	if len(f.rows) != len(ranges)+1 || f.rows[len(ranges)] != other {
		t.Fatal("head insertion or all-scope incomplete")
	}
	for _, r := range ranges {
		for _, uid := range []int{0, 1000, 10101, 10103, 110101, 110103} {
			if uid >= r.first && uid <= r.last {
				t.Fatalf("excluded UID %d in %+v", uid, r)
			}
		}
	}
	f.rows = append([]string{other}, f.rows[:len(f.rows)-1]...)
	if err := changeIPv6Guard(f.run, true, nonce, ranges, "ready"); err == nil {
		t.Fatal("accepted guard behind another rule")
	}
	if err := changeIPv6Guard(f.run, true, nonce, ranges, "remove"); err != nil ||
		!slices.Equal(f.rows, []string{other}) {
		t.Fatalf("did not remove exact rows after benign reordering: %v", err)
	}
	foreign := "-A OUTPUT " + strings.Join(ipv6GuardRule(dnsUIDRange{10102, 10102}, "foreign", false), " ")
	f.rows = []string{foreign, other}
	if err := changeIPv6Guard(f.run, true, nonce, ranges, "remove"); err == nil ||
		!slices.Equal(f.rows, []string{foreign, other}) {
		t.Fatalf("wrong generation not rejected: %v", err)
	}
}

func TestIPv6GuardPriorOwner(t *testing.T) {
	const nonce = "0123456789abcdef0123456789abcdef"
	ranges := []dnsUIDRange{{10100, 10100}}
	f := &guardRunner{rows: []string{"-A OUTPUT ! -o lo -m owner --uid-owner 10100 -m comment --comment wbd_android_ipv6_egress_"+nonce+" -j REJECT --reject-with icmp6-adm-prohibited"}}
	if err := changeIPv6Guard(f.run, true, nonce, ranges, "ready"); err == nil {
		t.Fatal("old guard counted as current")
	}
	if err := changeIPv6Guard(f.run, true, nonce, ranges, "remove"); err != nil || len(f.rows) != 0 {
		t.Fatalf("legacy exact recovery: %v", err)
	}
}
