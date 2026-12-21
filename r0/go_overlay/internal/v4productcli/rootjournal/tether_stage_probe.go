package rootjournal

import (
	"fmt"
	"path/filepath"
	"strconv"
)

// A diagnostic only: every row is a counter without a target. The test
// destination is WBD's private peer, never the physical outer endpoint.
// TCP/UDP use a single designated port so normal user traffic is not counted.
const TetherStageProbePort = 31802
const TetherStageJournal = "tether-stage-witness.json"

type TetherStageCounts map[string]uint64

func tetherStageProtocols() []string { return []string{"icmp", "tcp", "udp"} }

func tetherStageReadout() []string {
	return []string{"RAW", "RAW_END", "PRE", "PRE_END", "DNS_PRE", "DNS_END",
		"NONZERO_END", "INPUT", "INPUT_ORIG", "INPUT_DNS", "FORWARD", "FORWARD_TUN",
		"FORWARD_ORIG", "FORWARD_TUN_ORIG"}
}

func tetherStageMark(bit uint32) string { return fmt.Sprintf("0x%x/0x%x", bit, bit) }

func (p TetherPathPlan) stageRows() []tetherPathRow {
	var out []tetherPathRow
	for _, proto := range tetherStageProtocols() {
		build := func(table, chain, label string, late, original bool, extra ...string) {
			m := "wbd-tether-stage-" + strconv.Itoa(p.Slot) + "-" + proto + "-" + label
			row := []string{chain, "-i", p.Downstream, "-p", proto, "-m", proto}
			if proto == "icmp" {
				row = append(row, "--icmp-type", "8")
			} else if !original {
				row = append(row, "--dport", strconv.Itoa(TetherStageProbePort))
			}
			if original {
				row = append(row, "-m", "conntrack", "--ctdir", "ORIGINAL",
					"--ctorigsrc", p.IPv4CIDR, "--ctorigdst", TetherPathProbeIPv4+"/32")
				if proto != "icmp" {
					row = append(row, "--ctorigdstport", strconv.Itoa(TetherStageProbePort))
				}
			} else {
				row = append(row, "-s", p.IPv4CIDR, "-d", TetherPathProbeIPv4+"/32")
			}
			row = append(row, extra...)
			row = append(row, "-m", "comment", "--comment", m)
			out = append(out, tetherPathRow{table: table, chain: chain, marker: m, args: row, late: late})
		}
		build("raw", "PREROUTING", "RAW", false, false)
		build("raw", "PREROUTING", "RAW_END", true, false)
		build("mangle", "PREROUTING", "PRE", false, false)
		build("mangle", "PREROUTING", "PRE_END", true, false)
		dnsMatch := []string{"-m", "mark", "--mark", tetherStageMark(SystemDNSInputMark)}
		build("mangle", "PREROUTING", "DNS_PRE", false, false, dnsMatch...)
		build("mangle", "PREROUTING", "DNS_END", true, false, dnsMatch...)
		build("mangle", "PREROUTING", "NONZERO_END", true, false, "-m", "mark", "!", "--mark", "0x0/0xffffffff")
		build("mangle", "INPUT", "INPUT", false, false)
		build("mangle", "INPUT", "INPUT_ORIG", false, true)
		build("mangle", "INPUT", "INPUT_DNS", false, true, dnsMatch...)
		build("mangle", "FORWARD", "FORWARD", false, false)
		build("mangle", "FORWARD", "FORWARD_TUN", false, false, "-o", p.Tun)
		build("mangle", "FORWARD", "FORWARD_ORIG", false, true)
		build("mangle", "FORWARD", "FORWARD_TUN_ORIG", false, true, "-o", p.Tun)
		// Reads the actual mark of the diagnostic ICMP window without driver
		// payload capture or exporting fwmarks/NetIDs. Mixed or truncated
		// samples cannot establish an exact mark and are reported as such.
		if proto == "icmp" {
			for i := 0; i < 32; i++ {
				build("mangle", "PREROUTING", "bit"+strconv.Itoa(i), true, false,
					"-m", "mark", "--mark", tetherStageMark(uint32(1)<<i))
			}
		}
	}
	return out
}

func NewTetherStageProbe(f Runner, batch TetherFirewallBatch, dir string, p TetherPathPlan) (*TetherPathOwner, error) {
	return newTetherPathProbe(f, batch, filepath.Join(dir, TetherStageJournal), TetherStageJournal, "tether-stage-owner.lock", p, true)
}

func RecoverTetherStageProbe(f Runner, dir string) error {
	return recoverTetherPathProbe(f, filepath.Join(dir, TetherStageJournal), TetherStageJournal, "tether-stage-owner.lock", true)
}

func (s *TetherPathOwner) StageCounts(read Runner) (TetherStageCounts, error) {
	data, e := s.counts(read)
	if e != nil {
		return nil, e
	}
	out := make(TetherStageCounts)
	prefix := "wbd-tether-stage-" + strconv.Itoa(s.plan.Slot) + "-"
	for marker, count := range data {
		if len(marker) > len(prefix) && marker[:len(prefix)] == prefix {
			out[marker[len(prefix):]] = count
		}
	}
	return out, nil
}

func TetherStageResults(v TetherStageCounts) []string {
	var out []string
	for i, proto := range tetherStageProtocols() {
		upper := [...]string{"ICMP", "TCP", "UDP"}[i]
		if v[proto+"-RAW"] == 0 {
			out = append(out, upper+"_NO_RAW")
		}
		for _, s := range tetherStageReadout() {
			if v[proto+"-"+s] > 0 {
				out = append(out, upper+"_"+s)
			}
		}
	}
	return out
}

func (c TetherStageCounts) ICMPMark() (uint32, bool) {
	n := c["icmp-PRE_END"]
	if n == 0 || (c["icmp-DNS_END"] != 0 && c["icmp-DNS_END"] != n) ||
		(c["icmp-NONZERO_END"] != 0 && c["icmp-NONZERO_END"] != n) {
		return 0, false
	}
	var v uint32
	for i := 0; i < 32; i++ {
		b, present := c["icmp-bit"+strconv.Itoa(i)]
		if !present || (b != 0 && b != n) {
			return 0, false
		}
		if b != 0 {
			v |= uint32(1) << i
		}
	}
	// Cross-check the dedicated DNS and nonzero counters from the same
	// kernel listing: a concurrent packet cannot establish disagreement.
	if (v&SystemDNSInputMark != 0) != (c["icmp-DNS_END"] == n) ||
		(v != 0) != (c["icmp-NONZERO_END"] == n) {
		return 0, false
	}
	return v, true
}
