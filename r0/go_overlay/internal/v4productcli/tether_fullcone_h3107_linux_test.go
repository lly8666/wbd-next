//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"bufio"
	"crypto/rand"
	"encoding/hex"
	"fmt"
	"net/netip"
	"os"
	"os/exec"
	"path/filepath"
	"testing"
)

func TestH3107TetherConeOwnerWire(t *testing.T) {
	if os.Getenv("WBD_H3107_CONE_FIXTURE") != "1" || os.Getenv("GITHUB_ACTIONS") != "true" || os.Geteuid() != 0 {
		t.Skip("isolated owned veth fixture only")
	}
	path := filepath.Join(t.TempDir(), tetherConeFile)
	fw := func(args ...string) (string, error) {
		bin := os.Getenv("WBD_H3107_IPTABLES")
		if bin == "" {
			bin = "iptables"
		}
		out, err := exec.Command(bin, args...).CombinedOutput()
		if err != nil {
			return string(out), fmt.Errorf("iptables: %w: %s", err, out)
		}
		return string(out), nil
	}
	start := func() *ownedServerFullCone {
		subnet, lease := netip.MustParsePrefix("192.168.49.0/24"), netip.MustParseAddr("10.66.0.2")
		var c *ownedServerFullCone
		var err error
		if os.Getenv("WBD_H3107_IPTABLES") == "iptables-legacy" {
			var nonce [8]byte
			if _, e := rand.Read(nonce[:]); e != nil {
				t.Fatal(e)
			}
			c, err = installTetherConeXT(tetherConeSpec{"wbd_afc_" + hex.EncodeToString(nonce[:]), "down0", "up0", "xt", subnet, lease}, path, fw)
		} else {
			c, err = installOwnedTetherCone("down0", "up0", subnet, lease, path, fw)
		}
		if err != nil {
			t.Fatal(err)
		}
		return c
	}
	c := start()
	defer func() {
		if c != nil {
			_ = c.Close()
		}
	}()
	fmt.Println("WBD_H3107_CONE_ACTIVE")
	sc := bufio.NewScanner(os.Stdin)
	for sc.Scan() {
		switch sc.Text() {
		case "off":
			if c == nil {
				t.Fatal("already closed")
			}
			if err := c.Close(); err != nil {
				t.Fatal(err)
			}
			c = nil
			if _, err := os.Stat(path); !os.IsNotExist(err) {
				t.Fatal("journal not removed", err)
			}
			fmt.Println("WBD_H3107_CONE_OFF")
		case "on":
			if c != nil {
				t.Fatal("already active")
			}
			c = start()
			fmt.Println("WBD_H3107_CONE_ACTIVE")
		case "stop":
			if c != nil {
				if err := c.Close(); err != nil {
					t.Fatal(err)
				}
				c = nil
			}
			fmt.Println("WBD_H3107_CONE_STOP")
			return
		default:
			t.Fatal("unsupported fixture command")
		}
	}
}
