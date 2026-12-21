//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"errors"
	"fmt"
	"net/netip"
	"strconv"
	"strings"

	"github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
)

type coneXT struct {
	table string
	args  []string
}

func (x coneXT) run(fw rootjournal.Runner, op string) (string, error) {
	return fw(append([]string{"-w", "2", "-t", x.table, op}, x.args...)...)
}
func (s tetherConeSpec) chain(letter string) string { return "wa" + s.ID[len("wbd_afc_"):] + letter }
func (s tetherConeSpec) markText() string           { return fmt.Sprintf("0x%08x/0xffffffff", s.mark()) }
func (s tetherConeSpec) xtRule(table, chain string, check []string, target string, args ...string) coneXT {
	id := []string{"-m", "comment", "--comment", s.ID, "-j", target}
	return coneXT{table, append(append(append([]string{chain}, check...), id...), args...)}
}
func coneXTUDP() []string {
	return []string{"-p", "udp", "-m", "udp", "!", "--sport", "53", "!", "--dport", "53"}
}
func (s tetherConeSpec) xtLayout() []coneXT {
	return []coneXT{{"mangle", []string{s.chain("a")}}, {"mangle", []string{s.chain("i")}},
		{"nat", []string{s.chain("o")}}, {"nat", []string{s.chain("d")}}}
}
func (s tetherConeSpec) xtHooks() []coneXT {
	out := []string{"-o", s.Tun, "-s", s.Inside.String()}
	in := []string{"-i", s.Tun, "-d", s.Lease.String()}
	newCT := []string{"-m", "conntrack", "--ctstate", "NEW", "!", "--ctstatus", "CONFIRMED"}
	unmarked := []string{"-m", "connmark", "--mark", "0x0/0xffffffff"}
	marked := []string{"-m", "connmark", "--mark", s.markText()}
	mark := []string{"--set-xmark", s.markText()}
	return []coneXT{
		s.xtRule("mangle", "FORWARD", coneArgs([]string{"-i", s.Down}, out, coneXTUDP(), newCT, unmarked), "CONNMARK", mark...),
		s.xtRule("mangle", "POSTROUTING", coneArgs(out, coneXTUDP(), newCT, marked), s.chain("a")),
		s.xtRule("nat", "POSTROUTING", coneArgs(out, coneXTUDP(), marked), s.chain("o")),
		s.xtRule("nat", "PREROUTING", coneArgs(in, coneXTUDP()), s.chain("d")),
		s.xtRule("mangle", "FORWARD", coneArgs([]string{"-i", s.Tun, "-o", s.Down, "-d", s.Inside.String()}, coneXTUDP(),
			[]string{"-m", "conntrack", "--ctstate", "DNAT", "!", "--ctstatus", "CONFIRMED", "--ctorigdst", s.Lease.String()}, unmarked), s.chain("i")),
	}
}
func coneArgs(rows ...[]string) []string {
	var result []string
	for _, r := range rows {
		result = append(result, r...)
	}
	return result
}
func (s tetherConeSpec) xtMapping(src netip.AddrPort, port uint16) []coneXT {
	out := []string{"-s", src.Addr().String(), "-p", "udp", "--sport", strconv.Itoa(int(src.Port()))}
	external := strconv.Itoa(int(port))
	return []coneXT{
		s.xtRule("nat", s.chain("o"), out, "SNAT", "--to-source", netip.AddrPortFrom(s.Lease, port).String()),
		s.xtRule("mangle", s.chain("i"), []string{"-d", src.Addr().String(), "-p", "udp", "--dport", strconv.Itoa(int(src.Port())),
			"-m", "conntrack", "--ctorigdstport", external}, "CONNMARK", "--set-xmark", s.markText()),
		s.xtRule("nat", s.chain("d"), []string{"-p", "udp", "--dport", external}, "DNAT", "--to-destination", src.String()),
		s.xtRule("mangle", s.chain("a"), out, "RETURN"),
	}
}
func coneXTPresent(fw rootjournal.Runner, x coneXT) bool {
	_, err := x.run(fw, "-C")
	return err == nil
}
func coneXTDelete(fw rootjournal.Runner, x coneXT) error {
	if !coneXTPresent(fw, x) {
		return nil
	}
	_, err := x.run(fw, "-D")
	if err == nil && coneXTPresent(fw, x) {
		return errors.New("tether cone legacy rule still present")
	}
	return err
}
func (s tetherConeSpec) xtClean(fw rootjournal.Runner) error {
	var result error
	result = errors.Join(result, tetherConeForward(s, "-D", fw))
	for _, hook := range s.xtHooks() {
		result = errors.Join(result, coneXTDelete(fw, hook))
	}
	// Only delete our own isolated chains, and verify every entry was ours.
	for _, ch := range s.xtLayout() {
		output, err := ch.run(fw, "-S")
		if err != nil {
			list, listErr := fw("-w", "2", "-t", ch.table, "-S")
			if listErr != nil || strings.Contains(list, ch.args[0]) {
				result = errors.Join(result, err, listErr)
			}
			continue
		}
		for _, line := range strings.Split(output, "\n") {
			if !strings.HasPrefix(line, "-A ") {
				continue
			}
			words := strings.Fields(line)
			ours := false
			for i, k := range words {
				if k == "--comment" && i+1 < len(words) && strings.Trim(words[i+1], "\"") == s.ID {
					ours = true
				}
			}
			if !ours {
				return errors.Join(result, errors.New("foreign rule in tether cone chain"))
			}
		}
		if _, err = ch.run(fw, "-F"); err == nil {
			_, err = ch.run(fw, "-X")
		}
		result = errors.Join(result, err)
	}
	return errors.Join(result, rootjournal.RetireTetherConeUDP(s.mark(), s.Inside, s.Lease, netip.AddrPort{}, 0))
}

// GKI generally supplies xtables, not nf_tables. Packet allocation is
// queued only in POSTROUTING, after the scoped forward policy accepted
// it. Known sources, and all packets on a confirmed flow, stay in kernel.
func tetherConeXTOps(s tetherConeSpec, path string, fw rootjournal.Runner) fullConeTableOps {
	return fullConeTableOps{
		backend: "iptables-kernel-nat",
		install: func() error {
			for _, ch := range s.xtLayout() {
				if _, err := ch.run(fw, "-N"); err != nil {
					return err
				}
			}
			end := s.xtRule("mangle", s.chain("a"), nil, "NFQUEUE", "--queue-num", strconv.Itoa(int(s.queue())), "--queue-bypass")
			if _, err := end.run(fw, "-A"); err != nil {
				return err
			}
			if err := tetherConeForward(s, "-I", fw); err != nil {
				return err
			}
			for _, hook := range s.xtHooks() {
				if _, err := hook.run(fw, "-I"); err != nil {
					return err
				}
				if !coneXTPresent(fw, hook) {
					return errors.New("tether cone xtables hook not installed")
				}
			}
			return nil
		},
		mapping: func(src netip.AddrPort, port uint16, add bool) error {
			var result error
			rows := s.xtMapping(src, port)
			if add {
				// Activate before enqueue resumes at the next netfilter hook.
				for i, row := range rows {
					if _, err := row.run(fw, "-I"); err != nil {
						result = err
						for j := i; j >= 0; j-- {
							result = errors.Join(result, coneXTDelete(fw, rows[j]))
						}
						return result
					}
				}
				return nil
			}
			for i := len(rows) - 1; i >= 0; i-- {
				result = errors.Join(result, coneXTDelete(fw, rows[i]))
			}
			return errors.Join(result, rootjournal.RetireTetherConeUDP(s.mark(), s.Inside, s.Lease, src, port))
		},
		active: func() (map[netip.AddrPort]bool, error) {
			return rootjournal.ActiveTetherConeUDP(s.mark(), s.Inside, s.Lease)
		},
		remove: func() error { return recoverOwnedTetherCone(path, fw) },
	}
}
