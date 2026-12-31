//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"errors"
	"strings"
	"testing"
)

func TestH3361ColdScopeCleanupErrorRetainedOnce(t *testing.T) {
	m := &originalServerColdMux{}
	if m.closeErrorLocked() != nil {
		t.Fatal("clean close produced an error")
	}
	first := errors.New("first concrete cleanup failure")
	m.noteCloseErrorLocked(first)
	for i := 0; i < 1000; i++ {
		m.noteCloseErrorLocked(nil)
	}
	if m.closeErr != first || m.closeFailures != 1 || m.closeErrorLocked() != first {
		t.Fatal("successful retries retained or replaced a concrete error")
	}
	other := errors.New("another cleanup failure")
	for i := 0; i < 1000; i++ {
		m.noteCloseErrorLocked(other)
	}
	got := m.closeErrorLocked()
	if m.closeErr != first || m.closeFailures != 1001 || !errors.Is(got, first) ||
		!strings.Contains(got.Error(), "1001 failures") || len(got.Error()) > 200 {
		t.Fatalf("unbounded or lost Stop error: %v", got)
	}
	m.closeFailures = ^uint64(0)
	m.noteCloseErrorLocked(other)
	if m.closeFailures != ^uint64(0) || !errors.Is(m.closeErrorLocked(), first) {
		t.Fatal("failure count wrapped or lost first error")
	}
}
