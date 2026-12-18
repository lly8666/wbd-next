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
		if os.Getenv("WBD_FD_TEST_REAL_TUN") == "1" {
			source := createPrivateTestTun(t)
			defer source.Close()
			if _, _, err := peer.WriteMsgUnix([]byte{'T'}, syscall.UnixRights(int(source.Fd())), nil); err != nil {
				t.Fatal(err)
			}
			return
		}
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

	modes := []string{"wrong_uid", "excess", "single"}
	if os.Getenv("WBD_TEST_PRIVATE_TUN_NS") == "1" {
		modes = append(modes, "actual_kernel_tun")
	}
	for _, mode := range modes {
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
			if mode == "actual_kernel_tun" {
				child.Env = append(child.Env, "WBD_FD_TEST_REAL_TUN=1")
			}
			child.Stdout, child.Stderr = os.Stdout, os.Stderr
			if err := child.Start(); err != nil {
				t.Fatal(err)
			}
			childWaited := false
			defer func() {
				if !childWaited {
					_ = child.Wait()
				}
			}()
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
			if mode != "single" && mode != "actual_kernel_tun" {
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
			if mode == "actual_kernel_tun" {
				adopted, err := duplicateSystemTun(f, "wbdfdtest")
				if err != nil {
					t.Fatal(err)
				}
				defer adopted.Close()
				if err := f.Close(); err != nil {
					t.Fatal(err)
				}
				childWaited = true
				if err := child.Wait(); err != nil {
					t.Fatal(err)
				}
				if name, err := systemTunName(adopted); err != nil || name != "wbdfdtest" {
					t.Fatalf("TUN not retained after both IPC peers closed: %q %v", name, err)
				}
				return
			}
			got := make([]byte, 1)
			if _, err := f.Read(got); err != nil || got[0] != 7 {
				t.Fatalf("descriptor did not retain real pipe data: %v", err)
			}
		})
	}
}
