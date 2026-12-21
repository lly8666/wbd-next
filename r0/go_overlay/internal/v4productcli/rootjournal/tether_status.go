package rootjournal

import (
	"errors"
	"sync"
)

// AndroidTetherStatusReader accepts the Android 11+ component first and the
// in-process ConnectivityService used on Android 9/10 second. OEMs can
// backport either layout. Neither a CLI exit code nor a link name is proof
// of membership. This caches only a working source, never old tether rows.
type AndroidTetherStatusReader struct {
	mu     sync.Mutex
	legacy bool
}

func (s *AndroidTetherStatusReader) Read(run Runner) (string, error) {
	if run == nil {
		return "", errors.New("Android tether status command unavailable")
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	for _, legacy := range []bool{s.legacy, !s.legacy} {
		args := []string{"-t", "2", "tethering", "--short"}
		if legacy {
			args = []string{"-t", "2", "connectivity", "tethering", "--short"}
		}
		out, err := run(args...)
		if err == nil {
			if _, err = AndroidTetherLinks(out); err == nil {
				s.legacy = legacy
				return out, nil
			}
		}
	}
	return "", errors.New("Android tether interface status could not be verified")
}
