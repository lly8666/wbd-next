//go:build linux

package rootjournal

import (
	"fmt"
	"strconv"
	"strings"
)

// Only managed plain DNS for this profile on the selected physical Android
// Network. Answer policy and upstream selection are shared with IPv4.
// OUTPUT REDIRECT selects ::1 before the existing non-loopback IPv6 reject.
func (p managedDNSPlan) dns6Redirects() [][]string {
	if len(p.Resolvers6) == 0 {
		return nil
	}
	var rows [][]string
	for _, span := range p.Ranges {
		uid := strconv.Itoa(span.First)
		if span.First != span.Last {
			uid += "-" + strconv.Itoa(span.Last)
		}
		for _, resolver := range p.Resolvers6 {
			for _, proto := range []string{"udp", "tcp"} {
				rows = append(rows, []string{"OUTPUT", "-d", resolver.String()+"/128", "!", "-o", "lo", "-p", proto, "-m", proto, "--dport", "53",
					"-m", "mark", "--mark", fmt.Sprintf("0x%x/0xffff", p.NetID), "-m", "owner", "--uid-owner", uid,
					"-m", "comment", "--comment", p.Link, "-j", "REDIRECT", "--to-ports", strconv.Itoa(p.Port)})
			}
		}
	}
	return rows
}

func (p managedDNSPlan) dns6Guards() [][]string {
	if len(p.Resolvers6) == 0 {
		return nil
	}
	rows := p.guards()
	for _, row := range rows {
		for i, v := range row {
			switch v {
			case "127.0.0.1/32":
				row[i] = "::1/128"
			case managedDNSMarker:
				row[i] = p.Link
			}
		}
	}
	return rows
}

// Reuse the IPv4 owner's journal/nonce, normalised readback, and the existing
// no-flush IPv6 transaction. Never delete by table position or broad prefix.
func (s *ManagedDNSOwner) checkDNS6(table, chain string, rows [][]string) ([][]string, error) {
	v6 := *s
	v6.fw = func(args ...string) (string, error) {
		return s.fw(append([]string{DNS6Tool}, args...)...)
	}
	return v6.checkFirewall(table, chain, rows)
}

const DNS6Tool = "managed-dns-ip6tables"

func (s *ManagedDNSOwner) batch6(table, action string, rows [][]string) error {
	if len(rows) == 0 {
		return nil
	}
	var b strings.Builder
	b.WriteString("*" + table + "\n")
	for _, row := range rows {
		b.WriteString(action + " " + strings.Join(row, " ") + "\n")
	}
	b.WriteString("COMMIT\n")
	_, err := s.ip(IPv6GuardBatch, b.String())
	return err
}
