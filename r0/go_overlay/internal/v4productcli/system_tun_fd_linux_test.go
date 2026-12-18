//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"errors"
	"os"
	"syscall"
	"testing"
)

func TestSystemTunDuplicateLifecycle(t *testing.T) {
	source, write, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	defer source.Close()
	defer write.Close()
	if _, err := duplicateSystemTun(source, "tun0"); !errors.Is(err, syscall.ENOTTY) {
		t.Fatalf("unrelated fd was not rejected: %v", err)
	}
	inspect := func(*os.File) (string, error) { return "tun0", nil }
	if _, err := duplicateSystemTunWith(source, "tun1", inspect); err == nil {
		t.Fatal("interface mismatch was not rejected")
	}
	clone, err := duplicateSystemTunWith(source, "tun0", inspect)
	if err != nil {
		t.Fatal(err)
	}
	defer clone.Close()
	flags, _, errno := syscall.Syscall(syscall.SYS_FCNTL, clone.Fd(), syscall.F_GETFD, 0)
	if errno != 0 || flags&syscall.FD_CLOEXEC == 0 || clone.Fd() == source.Fd() {
		t.Fatal("duplicate is not a distinct close-on-exec file descriptor")
	}
	if err := source.Close(); err != nil {
		t.Fatal(err)
	}
	if _, err := write.Write([]byte{7}); err != nil {
		t.Fatal(err)
	}
	got := make([]byte, 1)
	if _, err := clone.Read(got); err != nil || got[0] != 7 {
		t.Fatalf("source close invalidated the duplicate: %v", err)
	}
}
