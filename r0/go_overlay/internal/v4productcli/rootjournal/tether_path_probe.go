package rootjournal

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/netip"
	"os"
	"strconv"
	"strings"
	"syscall"
)

// This witness only counts a diagnostic echo to the user's existing WBD
// private test endpoint. It never changes ACCEPT/DROP/NAT or packet marks.
const TetherPathProbeIPv4 = "10.66.0.1"
const tetherPathJournal = "tether-packet-witness.json"

type TetherPathPlan struct {
	Slot                      int
	Downstream, Tun, IPv4CIDR string
}
type TetherPathCounters struct {
	RawAny, RawSelected, ForwardAny, ForwardTun uint64
}
type TetherPathOwner struct {
	path string
	lock *os.File
	plan TetherPathPlan
	fw   Runner
}
type tetherPathRow struct {
	table, chain, marker string
	args                 []string
}

func (p TetherPathPlan) valid() bool {
	a, e := netip.ParsePrefix(p.IPv4CIDR)
	return e == nil && a.Addr().Is4() && a.Addr().IsPrivate() && a.Masked() == a &&
		a.Bits() >= 8 && a.Bits() <= 30 && p.Slot >= 1 && p.Slot <= 4 &&
		p.Tun != p.Downstream && nameOK(p.Tun) && nameOK(p.Downstream)
}
func (p TetherPathPlan) rows() []tetherPathRow {
	row := func(table, chain, stage string, scope ...string) tetherPathRow {
		m := "wbd-tether-probe-" + strconv.Itoa(p.Slot) + "-" + stage
		args := []string{chain, "-p", "icmp", "-m", "icmp", "--icmp-type", "8",
			"-s", p.IPv4CIDR, "-d", TetherPathProbeIPv4 + "/32"}
		args = append(args, scope...)
		args = append(args, "-m", "comment", "--comment", m)
		return tetherPathRow{table, chain, m, args}
	}
	return []tetherPathRow{
		row("raw", "PREROUTING", "raw"),
		row("raw", "PREROUTING", "selected", "-i", p.Downstream),
		row("mangle", "FORWARD", "forward"),
		row("mangle", "FORWARD", "tun", "-i", p.Downstream, "-o", p.Tun),
	}
}

func (s tetherPathRow) call(f Runner, op string) (string, error) {
	a := []string{"-w", "1", "-t", s.table, op}
	if op == "-I" {
		return f(append(append(a, s.chain, "1"), s.args[1:]...)...)
	}
	return f(append(a, s.args...)...)
}

func readTetherPathJournal(path string) (TetherPathPlan, bool, error) {
	var p TetherPathPlan
	f, e := openNoFollow(path, syscall.O_RDONLY, 0)
	if errors.Is(e, syscall.ENOENT) {
		return p, false, nil
	}
	if e != nil {
		return p, false, e
	}
	defer f.Close()
	st, e := f.Stat()
	if e != nil {
		return p, false, e
	}
	id, ok := st.Sys().(*syscall.Stat_t)
	if !ok || id.Uid != uint32(os.Geteuid()) || !st.Mode().IsRegular() || st.Mode().Perm() != 0600 || st.Size() > 512 {
		return p, false, errors.New("invalid tether observation journal")
	}
	d := json.NewDecoder(io.LimitReader(f, 513))
	d.DisallowUnknownFields()
	if d.Decode(&p) != nil || d.Decode(&struct{}{}) != io.EOF || !p.valid() {
		return p, false, errors.New("invalid tether observation plan")
	}
	return p, true, nil
}

func (s *TetherPathOwner) has(row tetherPathRow) (bool, error) {
	out, err := s.fw("-w", "1", "-t", row.table, "-S", row.chain)
	if err != nil {
		return false, err
	}
	n := 0
	for _, line := range strings.Split(out, "\n") {
		f := strings.Fields(line)
		for i := 0; i+1 < len(f); i++ {
			if f[i] == "--comment" && strings.Trim(f[i+1], "\"") == row.marker {
				n++
			}
		}
	}
	if n > 1 {
		return false, errors.New("duplicate tether observation rule")
	}
	if n == 0 {
		return false, nil
	}
	_, err = row.call(s.fw, "-C")
	return err == nil, err
}

func (s *TetherPathOwner) remove() error {
	for _, row := range s.plan.rows() {
		ok, e := s.has(row)
		if e != nil {
			return e
		}
		if ok {
			if _, e = row.call(s.fw, "-D"); e != nil {
				return e
			}
		}
		if remain, e := s.has(row); e != nil || remain {
			return errors.Join(e, errors.New("tether observation remove not verified"))
		}
	}
	if err := os.Remove(s.path); err != nil {
		return err
	}
	return parentSync(s.path)
}

func RecoverTetherPathProbe(f Runner, path string) error {
	if _, e := os.Lstat(path); errors.Is(e, os.ErrNotExist) {
		return nil
	}
	l, e := tetherOwnerLock(path, tetherPathJournal, "tether-path-owner.lock")
	if e != nil {
		return e
	}
	defer l.Close()
	p, ok, e := readTetherPathJournal(path)
	if e != nil || !ok {
		return e
	}
	return (&TetherPathOwner{path: path, fw: f, plan: p}).remove()
}

func NewTetherPathProbe(f Runner, path string, p TetherPathPlan) (*TetherPathOwner, error) {
	if f == nil || !p.valid() {
		return nil, errors.New("invalid tether observation request")
	}
	l, e := tetherOwnerLock(path, tetherPathJournal, "tether-path-owner.lock")
	if e != nil {
		return nil, e
	}
	s := &TetherPathOwner{path: path, fw: f, plan: p, lock: l}
	fail := func(e error) (*TetherPathOwner, error) { return nil, errors.Join(e, l.Close()) }
	if _, found, e := readTetherPathJournal(path); e != nil || found {
		return fail(errors.Join(e, errors.New("previous tether report needs recovery")))
	}
	for _, row := range p.rows() {
		ok, e := s.has(row)
		if e != nil || ok {
			return fail(errors.Join(e, errors.New("unexpected tether observer state")))
		}
	}
	j, e := openNoFollow(path, syscall.O_WRONLY|syscall.O_CREAT|syscall.O_EXCL, 0600)
	if e != nil {
		return fail(e)
	}
	e = json.NewEncoder(j).Encode(p)
	if e == nil {
		e = j.Sync()
	}
	if e = errors.Join(e, j.Close()); e != nil {
		_ = os.Remove(path)
		return fail(e)
	}
	if e = parentSync(path); e != nil {
		return fail(errors.Join(e, s.remove()))
	}
	for _, row := range p.rows() {
		if _, e = row.call(f, "-I"); e != nil {
			return fail(errors.Join(e, s.remove()))
		}
		if ok, e := s.has(row); e != nil || !ok {
			return fail(errors.Join(e, errors.New("tether probe not installed"), s.remove()))
		}
	}
	return s, nil
}

func (s *TetherPathOwner) Stop() error {
	if s == nil || s.lock == nil {
		return nil
	}
	e := errors.Join(s.remove(), s.lock.Close())
	s.lock = nil
	return e
}

func (s *TetherPathOwner) Counters(read Runner) (TetherPathCounters, error) {
	if s == nil || read == nil || s.lock == nil {
		return TetherPathCounters{}, errors.New("probe counters not active")
	}
	var c [4]uint64
	listings := map[string]string{}
	for i, row := range s.plan.rows() {
		out, exists := listings[row.table]
		if !exists {
			var err error
			out, err = read(row.table, row.chain)
			if err != nil {
				return TetherPathCounters{}, err
			}
			listings[row.table] = out
		}
		n := 0
		for _, l := range strings.Split(out, "\n") {
			if !strings.Contains(l, "/* "+row.marker+" */") {
				continue
			}
			p := strings.Fields(l)
			if len(p) < 3 {
				return TetherPathCounters{}, errors.New("invalid tether path counter")
			}
			var err error
			c[i], err = strconv.ParseUint(p[0], 10, 64)
			if err != nil {
				return TetherPathCounters{}, err
			}
			n++
		}
		if n != 1 {
			return TetherPathCounters{}, fmt.Errorf("tether path counter unavailable")
		}
	}
	return TetherPathCounters{c[0], c[1], c[2], c[3]}, nil
}
