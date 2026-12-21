package rootjournal

import (
	"encoding/json"
	"errors"
	"io"
	"os"
	"regexp"
	"strings"
	"syscall"
)

// Android's netd identifies each forwarding requester independently.
// A matching disable releases WBD's interest, not Android's hotspot owner.
// This deliberately does not use a global raw sysctl write or global NAT.
const TetherPlatformForwardJournal = "tether-platform-forward.json"

var tetherPlatformName = regexp.MustCompile("^wbdshare_[0-9a-f]{32}$")
var tetherBootID = regexp.MustCompile("^[0-9a-f-]{36}$")

type tetherForwardRecord struct{ Requester, Boot string }
type TetherPlatformForwardOwner struct {
	run  Runner
	lock *os.File
	path string
	rec  tetherForwardRecord
}

func androidNDCForward(run Runner, action, name string) error {
	if !tetherPlatformName.MatchString(name) || (action != "enable" && action != "disable") {
		return errors.New("invalid Android forwarding request")
	}
	out, e := run("ipfwd", action, name)
	rows := strings.Split(strings.TrimSpace(out), "\n")
	if e != nil || len(rows) == 0 || strings.TrimSpace(rows[len(rows)-1]) != "200 0 ipfwd operation succeeded" {
		return errors.New("Android netd did not acknowledge owned forwarding request")
	}
	return nil
}
func readTetherForwardRecord(path string) (tetherForwardRecord, bool, error) {
	var r tetherForwardRecord
	f, e := openNoFollow(path, syscall.O_RDONLY, 0)
	if errors.Is(e, syscall.ENOENT) {
		return r, false, nil
	}
	if e != nil {
		return r, false, e
	}
	defer f.Close()
	st, e := f.Stat()
	if e != nil {
		return r, false, e
	}
	id, ok := st.Sys().(*syscall.Stat_t)
	if !ok || id.Uid != uint32(os.Geteuid()) || !st.Mode().IsRegular() || st.Mode().Perm() != 0600 || st.Size() > 512 {
		return r, false, errors.New("invalid Android forwarding journal")
	}
	d := json.NewDecoder(io.LimitReader(f, 513))
	d.DisallowUnknownFields()
	if d.Decode(&r) != nil || d.Decode(&struct{}{}) != io.EOF || !tetherPlatformName.MatchString(r.Requester) || !tetherBootID.MatchString(r.Boot) {
		return r, false, errors.New("invalid Android forwarding requester")
	}
	return r, true, nil
}
func forgetTetherForward(path string) error {
	if e := os.Remove(path); e != nil {
		return e
	}
	return parentSync(path)
}
func RecoverTetherPlatformForward(run Runner, path, boot string) error {
	if _, e := os.Lstat(path); errors.Is(e, os.ErrNotExist) {
		return nil
	}
	if run == nil || !tetherBootID.MatchString(boot) {
		return errors.New("Android boot identification unavailable")
	}
	l, e := tetherOwnerLock(path, TetherPlatformForwardJournal, "tether-platform-fwd.lock")
	if e != nil {
		return e
	}
	defer l.Close()
	v, ok, e := readTetherForwardRecord(path)
	if e != nil || !ok {
		return e
	}
	if v.Boot == boot {
		if e = androidNDCForward(run, "disable", v.Requester); e != nil {
			return e
		}
	}
	return forgetTetherForward(path)
}
func NewTetherPlatformForward(run Runner, path, generation, boot string, ipForwarding func() bool) (*TetherPlatformForwardOwner, error) {
	p := tetherForwardRecord{"wbdshare_" + generation, boot}
	if run == nil || !tetherPlatformName.MatchString(p.Requester) || !tetherBootID.MatchString(boot) || ipForwarding == nil {
		return nil, errors.New("invalid Android forwarding owner")
	}
	l, e := tetherOwnerLock(path, TetherPlatformForwardJournal, "tether-platform-fwd.lock")
	if e != nil {
		return nil, e
	}
	fail := func(err error) (*TetherPlatformForwardOwner, error) { return nil, errors.Join(err, l.Close()) }
	if _, ok, e := readTetherForwardRecord(path); e != nil || ok {
		return fail(errors.Join(e, errors.New("previous Android forward owner needs Restore")))
	}
	f, e := openNoFollow(path, syscall.O_WRONLY|syscall.O_CREAT|syscall.O_EXCL, 0600)
	if e != nil {
		return fail(e)
	}
	e = json.NewEncoder(f).Encode(p)
	if e == nil {
		e = f.Sync()
	}
	e = errors.Join(e, f.Close())
	if e != nil {
		_ = os.Remove(path)
		return fail(e)
	}
	if e = parentSync(path); e != nil {
		_ = os.Remove(path)
		return fail(e)
	}
	// Journal first even on a Binder timeout where success is uncertain.
	if e = androidNDCForward(run, "enable", p.Requester); e != nil || !ipForwarding() {
		r := androidNDCForward(run, "disable", p.Requester)
		if r == nil {
			r = forgetTetherForward(path)
		}
		return fail(errors.Join(e, r, errors.New("Android forwarding requester not verified")))
	}
	return &TetherPlatformForwardOwner{run: run, path: path, lock: l, rec: p}, nil
}
func (s *TetherPlatformForwardOwner) Stop() error {
	if s == nil || s.lock == nil {
		return nil
	}
	e := androidNDCForward(s.run, "disable", s.rec.Requester)
	if e == nil {
		e = forgetTetherForward(s.path)
	}
	e = errors.Join(e, s.lock.Close())
	s.lock = nil
	return e
}
