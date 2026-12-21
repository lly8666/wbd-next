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
	rows []tetherPathRow
}
type tetherPathRow struct {
	table, chain, marker string
	args                 []string
	late                 bool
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
		return tetherPathRow{table: table, chain: chain, marker: m, args: args}
	}
	return []tetherPathRow{
		row("raw", "PREROUTING", "raw"),
		row("raw", "PREROUTING", "selected", "-i", p.Downstream),
		row("mangle", "FORWARD", "forward"),
		row("mangle", "FORWARD", "tun", "-i", p.Downstream, "-o", p.Tun),
	}
}

func (s tetherPathRow) change(op string) []string {
	if op == "-I" && s.late {
		op = "-A"
	}
	if op == "-I" {
		return append([]string{op, s.chain, "1"}, s.args[1:]...)
	}
	return append([]string{op}, s.args...)
}

func (s tetherPathRow) call(f Runner, op string) (string, error) {
	return f(append([]string{"-w", "1", "-t", s.table}, s.change(op)...)...)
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

func (s *TetherPathOwner) states() ([]bool, error) {
	present := make([]bool, len(s.rows))
	listings := make(map[[2]string]map[string]int)
	for i, row := range s.rows {
		key := [2]string{row.table, row.chain}
		m, exists := listings[key]
		if !exists {
			out, err := s.fw("-w", "1", "-t", row.table, "-S", row.chain)
			if err != nil {
				return nil, err
			}
			m = make(map[string]int)
			for _, line := range strings.Split(out, "\n") {
				f := strings.Fields(line)
				for k := 0; k+1 < len(f); k++ {
					if f[k] == "--comment" {
						m[strings.Trim(f[k+1], "\\\"")]++
					}
				}
			}
			listings[key] = m
		}
		switch m[row.marker] {
		case 0:
		case 1:
			if _, err := row.call(s.fw, "-C"); err != nil {
				return nil, err
			}
			present[i] = true
		default:
			return nil, errors.New("duplicate tether observation rule")
		}
	}
	return present, nil
}

func (s *TetherPathOwner) remove() error {
	state, e := s.states()
	if e != nil {
		return e
	}
	for i, row := range s.rows {
		if state[i] {
			if _, e = row.call(s.fw, "-D"); e != nil {
				return e
			}
		}
	}
	state, e = s.states()
	if e != nil {
		return e
	}
	for _, remain := range state {
		if remain {
			return errors.New("tether observation remove not verified")
		}
	}
	if err := os.Remove(s.path); err != nil {
		return err
	}
	return parentSync(s.path)
}

func witnessRows(p TetherPathPlan, extended bool) []tetherPathRow {
	if extended {
		return p.stageRows()
	}
	return p.rows()
}

func RecoverTetherPathProbe(f Runner, path string) error {
	return recoverTetherPathProbe(f, path, tetherPathJournal, "tether-path-owner.lock", false)
}

func recoverTetherPathProbe(f Runner, path, name, lock string, extended bool) error {
	if _, e := os.Lstat(path); errors.Is(e, os.ErrNotExist) {
		return nil
	}
	l, e := tetherOwnerLock(path, name, lock)
	if e != nil {
		return e
	}
	defer l.Close()
	p, ok, e := readTetherPathJournal(path)
	if e != nil || !ok {
		return e
	}
	return (&TetherPathOwner{path: path, fw: f, plan: p, rows: witnessRows(p, extended)}).remove()
}

func NewTetherPathProbe(f Runner, path string, p TetherPathPlan) (*TetherPathOwner, error) {
	return newTetherPathProbe(f, nil, path, tetherPathJournal, "tether-path-owner.lock", p, false)
}

func newTetherPathProbe(f Runner, batch TetherFirewallBatch, path, name, lock string, p TetherPathPlan, extended bool) (*TetherPathOwner, error) {
	if f == nil || !p.valid() {
		return nil, errors.New("invalid tether observation request")
	}
	l, e := tetherOwnerLock(path, name, lock)
	if e != nil {
		return nil, e
	}
	s := &TetherPathOwner{path: path, fw: f, plan: p, lock: l, rows: witnessRows(p, extended)}
	fail := func(e error) (*TetherPathOwner, error) { return nil, errors.Join(e, l.Close()) }
	if _, found, e := readTetherPathJournal(path); e != nil || found {
		return fail(errors.Join(e, errors.New("previous tether report needs recovery")))
	}
	state, e := s.states()
	if e != nil {
		return fail(e)
	}
	for _, ok := range state {
		if ok {
			return fail(errors.New("unexpected tether observer state"))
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
	if batch == nil {
		for _, row := range s.rows {
			if _, e = row.call(f, "-I"); e != nil {
				return fail(errors.Join(e, s.remove()))
			}
		}
	} else {
		for _, table := range []string{"raw", "mangle"} {
			var commands [][]string
			for _, row := range s.rows {
				if row.table == table {
					commands = append(commands, row.change("-I"))
				}
			}
			if len(commands) != 0 {
				if e = batch(table, commands); e != nil {
					return fail(errors.Join(e, s.remove()))
				}
			}
		}
	}
	state, e = s.states()
	if e != nil {
		return fail(errors.Join(e, s.remove()))
	}
	for _, ok := range state {
		if !ok {
			return fail(errors.Join(errors.New("tether probe not installed"), s.remove()))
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
	if s == nil || len(s.rows) != 4 {
		return TetherPathCounters{}, errors.New("legacy probe counters not active")
	}
	data, e := s.counts(read)
	if e != nil {
		return TetherPathCounters{}, e
	}
	return TetherPathCounters{data[s.rows[0].marker], data[s.rows[1].marker], data[s.rows[2].marker], data[s.rows[3].marker]}, nil
}

func (s *TetherPathOwner) counts(read Runner) (map[string]uint64, error) {
	if s == nil || read == nil || s.lock == nil {
		return nil, errors.New("probe counters not active")
	}
	c := make(map[string]uint64)
	listings := map[[2]string]string{}
	for _, row := range s.rows {
		key := [2]string{row.table, row.chain}
		out, exists := listings[key]
		if !exists {
			var err error
			out, err = read(row.table, row.chain)
			if err != nil {
				return nil, err
			}
			listings[key] = out
		}
		n := 0
		for _, l := range strings.Split(out, "\n") {
			if !strings.Contains(l, "/* "+row.marker+" */") {
				continue
			}
			p := strings.Fields(l)
			if len(p) < 3 {
				return nil, errors.New("invalid tether path counter")
			}
			var err error
			c[row.marker], err = strconv.ParseUint(p[0], 10, 64)
			if err != nil {
				return nil, err
			}
			n++
		}
		if n != 1 {
			return nil, fmt.Errorf("tether path counter unavailable")
		}
	}
	return c, nil
}
