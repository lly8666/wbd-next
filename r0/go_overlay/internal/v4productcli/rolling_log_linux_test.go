//go:build linux && !android && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"bytes"
	"fmt"
	"log"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"golang.org/x/sys/unix"
)

func TestLinuxRollingLogTailAndCap(t *testing.T) {
	path := filepath.Join(t.TempDir(), "client.log")
	old := append(bytes.Repeat([]byte{'x'}, 128), bytes.Repeat([]byte{'y'}, 64)...)
	if err := os.WriteFile(path, old, 0600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path+".previous", bytes.Repeat([]byte{'z'}, 192), 0600); err != nil {
		t.Fatal(err)
	}
	w, err := openRollingLinuxLog(path, 64)
	if err != nil {
		t.Fatal(err)
	}
	defer w.close()
	before, err := os.ReadFile(path)
	if err != nil || !bytes.Equal(before, old[len(old)-64:]) {
		t.Fatalf("latest tail not retained: %q %v", before, err)
	}
	previous, err := os.ReadFile(path + ".previous")
	if err != nil || len(previous) != 64 {
		t.Fatalf("previous cap: %d %v", len(previous), err)
	}
	if err := w.append([]byte("fresh-line\n")); err != nil {
		t.Fatal(err)
	}
	previous, err = os.ReadFile(path + ".previous")
	if err != nil || !bytes.Equal(previous, before) {
		t.Fatalf("rotation lost latest prior tail: %q %v", previous, err)
	}
	for i := 0; i < 20; i++ {
		if err := w.append([]byte(fmt.Sprintf("line-%02d\n", i))); err != nil {
			t.Fatal(err)
		}
	}
	// Even a very large write is bounded to exactly two recent files.
	if err := w.append(bytes.Repeat([]byte{'k'}, 257)); err != nil {
		t.Fatal(err)
	}
	if err := w.append([]byte("last\n")); err != nil {
		t.Fatal(err)
	}
	for _, name := range []string{path, path + ".previous"} {
		st, err := os.Stat(name)
		if err != nil || st.Size() > 64 {
			t.Fatalf("file not capped %s: %v %v", name, st, err)
		}
	}
	final, err := os.ReadFile(path)
	if err != nil || !bytes.HasSuffix(final, []byte("last\n")) {
		t.Fatalf("latest line missing: %q %v", final, err)
	}
}

// Run descriptor replacement in a subprocess, never in the test runner.
func TestLinuxRollingLogChild(t *testing.T) {
	path := os.Getenv("WBD_TEST_ROLLING_LOG_CHILD")
	if path == "" {
		return
	}
	stop, err := startLinuxRollingLog(path)
	if err != nil {
		t.Fatal(err)
	}
	// More than two 4 MiB files, using the actual process descriptors.
	row := strings.Repeat("x", 1023) + "\n"
	for i := 0; i < 13*1024; i++ {
		if _, err := fmt.Fprint(os.Stdout, row); err != nil {
			stop()
			t.Fatal(err)
		}
	}
	fmt.Fprintln(os.Stdout, "GO_STDOUT_LAST_IN_FILE")
	log.Print("GO_LOGGER_LAST_IN_FILE")
	if _, err := unix.Write(2, []byte("DIRECT_NATIVE_FD2_LAST_IN_FILE\n")); err != nil {
		stop()
		t.Fatal(err)
	}
	stop()
	fmt.Fprintln(os.Stdout, "STDOUT_RESTORED_AFTER_LOG")
	fmt.Fprintln(os.Stderr, "STDERR_RESTORED_AFTER_LOG")
}

func TestLinuxRollingLogProcessDescriptors(t *testing.T) {
	path := filepath.Join(t.TempDir(), "native.log")
	cmd := exec.Command(os.Args[0], "-test.run=^TestLinuxRollingLogChild$")
	cmd.Env = append(os.Environ(), "WBD_TEST_ROLLING_LOG_CHILD="+path)
	out, err := cmd.CombinedOutput()
	if err != nil {
		t.Fatalf("child: %v %s", err, out)
	}
	for _, marker := range []string{"STDOUT_RESTORED_AFTER_LOG", "STDERR_RESTORED_AFTER_LOG"} {
		if !bytes.Contains(out, []byte(marker)) {
			t.Fatalf("missing restored descriptor receipt %s: %s", marker, out)
		}
	}
	for _, name := range []string{path, path + ".previous"} {
		st, err := os.Stat(name)
		if err != nil || st.Size() > linuxLogFileLimit {
			t.Fatalf("file not capped %s: %v %v", name, st, err)
		}
	}
	body, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	for _, marker := range []string{"GO_STDOUT_LAST_IN_FILE", "GO_LOGGER_LAST_IN_FILE", "DIRECT_NATIVE_FD2_LAST_IN_FILE"} {
		if !bytes.Contains(body, []byte(marker)) || bytes.Contains(out, []byte(marker)) {
			t.Fatalf("descriptor capture missing or leaked %s", marker)
		}
	}
	if bytes.Contains(body, []byte("RESTORED_AFTER_LOG")) || bytes.Contains(out, []byte("WBD_LOG_FILE_DRAIN_TIMEOUT")) {
		t.Fatal("descriptors were not cleanly drained/restored")
	}
}
