package rootjournal

import (
	"errors"
	"fmt"
	"strconv"
	"strings"
)

const ipv6GuardMark = "wbd_android_ipv6_egress_"

// These two operations are delegated to the existing Android journal Runner,
// using ip6tables -S OUTPUT and one no-flush ip6tables-restore transaction.
const (
	IPv6GuardList  = "ipv6-egress-list"
	IPv6GuardBatch = "ipv6-egress-batch"
)

func ipv6GuardRule(scope dnsUIDRange, nonce string, numericRange bool) []string {
	uid := strconv.Itoa(scope.first)
	if numericRange || scope.first != scope.last {
		uid += "-" + strconv.Itoa(scope.last)
	}
	return []string{"!", "-o", "lo", "-m", "owner", "--uid-owner", uid,
		"-m", "comment", "--comment", ipv6GuardMark + nonce,
		"-j", "REJECT", "--reject-with", "icmp6-adm-prohibited"}
}

type ipv6GuardState struct {
	present map[int]bool
	atHead  bool
}

func readIPv6Guard(run Runner, nonce string, ranges []dnsUIDRange) (ipv6GuardState, error) {
	state := ipv6GuardState{present: map[int]bool{}, atHead: true}
	out, err := run(IPv6GuardList)
	if err != nil {
		return state, fmt.Errorf("Android selected apps IPv6 rule readback: %w", err)
	}
	expected := map[string]int{}
	for i, r := range ranges {
		for _, numericRange := range []bool{false, true} {
			expected[strings.Join(ipv6GuardRule(r, nonce, numericRange), " ")] = i
		}
	}
	foreignOrSystemRule := false
	for _, line := range strings.Split(out, "\n") {
		fields := strings.Fields(line)
		if len(fields) < 2 || fields[0] != "-A" || fields[1] != "OUTPUT" {
			continue
		}
		marked := false
		for i := 2; i+1 < len(fields); i++ {
			if fields[i] == "--comment" {
				fields[i+1] = strings.Trim(fields[i+1], "\"")
				marked = strings.HasPrefix(fields[i+1], ipv6GuardMark)
				break
			}
		}
		if !marked {
			foreignOrSystemRule = true
			continue
		}
		i, ok := expected[strings.Join(fields[2:], " ")]
		if !ok || state.present[i] {
			return state, errors.New("Android IPv6 egress rule owned by another generation or unexpected selector")
		}
		state.present[i] = true
		state.atHead = state.atHead && !foreignOrSystemRule
	}
	return state, nil
}

func changeIPv6Guard(run Runner, enabled bool, nonce string, ranges []dnsUIDRange, action string) error {
	if !enabled {
		return nil
	}
	state, err := readIPv6Guard(run, nonce, ranges)
	if err != nil {
		return err
	}
	switch action {
	case "empty":
		if len(state.present) != 0 {
			return errors.New("Android IPv6 egress rule unexpectedly present")
		}
		return nil
	case "ready":
		if len(state.present) != len(ranges) || !state.atHead {
			return errors.New("Android selected apps IPv6 egress guard not effective at OUTPUT head")
		}
		return nil
	case "add", "remove":
	default:
		return errors.New("invalid Android IPv6 egress action")
	}
	if action == "add" && (len(state.present) != 0 || len(ranges) == 0) {
		return errors.New("Android IPv6 egress rule cannot take selected app scope")
	}
	if action == "remove" && len(state.present) == 0 {
		return nil
	}
	var restore strings.Builder
	restore.WriteString("*filter\n")
	for i, r := range ranges {
		prefix := "-I OUTPUT 1 "
		if action == "remove" {
			if !state.present[i] {
				continue
			}
			prefix = "-D OUTPUT "
		}
		restore.WriteString(prefix + strings.Join(ipv6GuardRule(r, nonce, false), " ") + "\n")
	}
	restore.WriteString("COMMIT\n")
	if _, err = run(IPv6GuardBatch, restore.String()); err != nil {
		return fmt.Errorf("Android selected apps IPv6 rule setup/cleanup: %w", err)
	}
	if action == "add" {
		return changeIPv6Guard(run, enabled, nonce, ranges, "ready")
	}
	return changeIPv6Guard(run, enabled, nonce, ranges, "empty")
}
