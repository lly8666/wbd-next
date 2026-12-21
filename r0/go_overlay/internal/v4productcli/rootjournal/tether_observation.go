package rootjournal

import (
	"errors"
	"strconv"
	"strings"
)

type TetherForwardObservation struct {
	ToTunnel, ToDownstream, SNAT uint64
}

// ObserveForwarding only reads counters from this owner's known IPv4 rules.
// SNAT counts new mappings, not every packet. FORWARD counts show socket
// traffic reaching those rules, not whether a remote endpoint replied.
func (s *TetherOwner) ObserveForwarding(read Runner) (TetherForwardObservation, error) {
	if s == nil || s.lock == nil || read == nil {
		return TetherForwardObservation{}, errors.New("no owned Android sharing observation")
	}
	fwd, nat := "FORWARD", "POSTROUTING"
	if s.plan.platform() {
		fwd, nat = s.plan.forwardChain(), s.plan.natChain()
	}
	a, e := read("filter", fwd)
	if e != nil {
		return TetherForwardObservation{}, e
	}
	b, e := read("nat", nat)
	if e != nil {
		return TetherForwardObservation{}, e
	}
	return readTetherForwardObservation(s.plan, a, b)
}

func readTetherForwardObservation(p TetherPlan, forward, nat string) (TetherForwardObservation, error) {
	var o TetherForwardObservation
	seen := [3]bool{}
	marker := "/* " + p.marker() + " */"
	lease := strings.TrimSuffix(p.Lease, "/32")
	for j, listing := range []string{forward, nat} {
		for _, line := range strings.Split(listing, "\n") {
			if !strings.Contains(line, marker) {
				continue
			}
			f := strings.Fields(line)
			if len(f) < 10 {
				return o, errors.New("short Android sharing counter row")
			}
			count, err := strconv.ParseUint(f[0], 10, 64)
			if err != nil {
				return o, err
			}
			k := -1
			switch {
			case j == 0 && f[2] == "ACCEPT" && f[5] == p.Downstream && f[6] == p.Tun && f[7] == p.Subnet:
				k = 0
				o.ToTunnel = count
			case j == 0 && f[2] == "ACCEPT" && f[5] == p.Tun && f[6] == p.Downstream && f[8] == p.Subnet:
				k = 1
				o.ToDownstream = count
			case j == 1 && f[2] == "SNAT" && f[6] == p.Tun && f[7] == p.Subnet && f[len(f)-1] == "to:"+lease:
				k = 2
				o.SNAT = count
			}
			if k < 0 || seen[k] {
				return o, errors.New("unexpected Android sharing counter row")
			}
			seen[k] = true
		}
	}
	if !seen[0] || !seen[1] || !seen[2] {
		return o, errors.New("owned Android sharing counters not all observed")
	}
	return o, nil
}
