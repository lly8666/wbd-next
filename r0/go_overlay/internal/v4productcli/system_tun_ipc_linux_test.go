//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"net"
	"os"
	"os/exec"
	"path/filepath"
	"syscall"
	"testing"
	"time"
)

func TestSystemTunOneShotProcessHandoff(t *testing.T) {
	if path := os.Getenv("WBD_FD_TEST_PEER"); path != "" {
		peer, err := net.DialUnix("unixpacket", nil, &net.UnixAddr{Name: path, Net: "unixpacket"})
		if err != nil {
			t.Fatal(err)
		}
		defer peer.Close()
		source, write, err := os.Pipe()
		if err != nil {
			t.Fatal(err)
		}
		defer source.Close()
		if _, err := write.Write([]byte{7}); err != nil {
			t.Fatal(err)
		}
		if err := write.Close(); err != nil {
			t.Fatal(err)
		}
		fds := []int{int(source.Fd())}
		if os.Getenv("WBD_FD_TEST_EXCESS") == "1" {
			fds = append(fds, fds[0])
		}
		if _, _, err := peer.WriteMsgUnix([]byte{'T'}, syscall.UnixRights(fds...), nil); err != nil {
			t.Fatal(err)
		}
		return
	}

	for _, mode := range []string{"wrong_uid", "excess", "single"} {
		t.Run(mode, func(t *testing.T) {
			path := filepath.Join(t.TempDir(), "s")
			listener, err := net.ListenUnix("unixpacket", &net.UnixAddr{Name: path, Net: "unixpacket"})
			if err != nil {
				t.Fatal(err)
			}
			defer listener.Close()
			deadline := time.Now().Add(4 * time.Second)
			if err := listener.SetDeadline(deadline); err != nil {
				t.Fatal(err)
			}
			child := exec.Command(os.Args[0], "-test.run", "^TestSystemTunOneShotProcessHandoff$")
			child.Env = append(os.Environ(), "WBD_FD_TEST_PEER="+path)
			if mode == "excess" {
				child.Env = append(child.Env, "WBD_FD_TEST_EXCESS=1")
			}
			child.Stdout, child.Stderr = os.Stdout, os.Stderr
			if err := child.Start(); err != nil {
				t.Fatal(err)
			}
			defer child.Wait()
			peer, err := listener.AcceptUnix()
			if err != nil {
				t.Fatal(err)
			}
			defer peer.Close()
			if err := peer.SetDeadline(deadline); err != nil {
				t.Fatal(err)
			}
			expected := uint32(os.Getuid())
			if mode == "wrong_uid" {
				expected++
			}
			f, err := receiveSystemTunFD(peer, expected)
			if mode != "single" {
				if err == nil {
					f.Close()
					t.Fatal("accepted unauthorized sender or excess descriptors")
				}
				return
			}
			if err != nil {
				t.Fatal(err)
			}
			defer f.Close()
			flags, _, errno := syscall.Syscall(syscall.SYS_FCNTL, f.Fd(), syscall.F_GETFD, 0)
			if errno != 0 || flags&syscall.FD_CLOEXEC == 0 {
				t.Fatal("received FD could be inherited")
			}
			got := make([]byte, 1)
			if _, err := f.Read(got); err != nil || got[0] != 7 {
				t.Fatalf("descriptor did not retain real pipe data: %v", err)
			}
		})
	}
}
