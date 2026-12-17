//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"crypto/sha256"
	"encoding/binary"
	"encoding/hex"
	"net/netip"
	"syscall"
	"testing"
)

// Golden digests derive from the complete NLA buffers independently emitted
// by nft 1.0.2 --check --debug=mnl in an empty Linux network namespace, using
// the matching fullConeRules program. Headers removed: sequence, process and
// nfgenmsg are transport concerns. Digest framing is cmd byte + BE length +
// attrs for each message, in original order (native-endian NLA envelopes).
func TestFullConeNFTProgramCLIGolden(t *testing.T) {
	if binary.NativeEndian.Uint16([]byte{1, 0}) != 1 {
		t.Skip("CLI reference has little-endian attribute envelopes")
	}
	for _, tc := range []struct{ prefix, want string }{
		{"10.83.0.0/24", "66188051ee0f76abb71d5788ac819b7a7c8b0661943d18640564ec6275b91dfd"},
		{"10.83.128.0/17", "95a19643ee41230a67a5f6344240f18fb6a21ccf043f9583d89bc9a99567ab47"},
	} {
		t.Run(tc.prefix, func(t *testing.T) {
			p := fullConeNFTProgram("wbd_fc_probe", "tun", "uplink", netip.MustParsePrefix(tc.prefix), netip.MustParseAddr("198.18.70.1"), 4141)
			if len(p) != 13 {
				t.Fatalf("got %d program items, want 13", len(p))
			}
			h := sha256.New()
			for i, m := range p {
				wantFlags := uint16(syscall.NLM_F_CREATE | syscall.NLM_F_EXCL)
				if m.cmd == fcpNewRule {
					wantFlags = syscall.NLM_F_CREATE | syscall.NLM_F_APPEND
				}
				if m.flags != wantFlags {
					t.Fatalf("program item %d flags=%#x want %#x", i, m.flags, wantFlags)
				}
				h.Write(binary.BigEndian.AppendUint32([]byte{m.cmd}, uint32(len(m.attrs))))
				h.Write(m.attrs)
			}
			if got := hex.EncodeToString(h.Sum(nil)); got != tc.want {
				t.Fatalf("nf_tables program attrs %s want original nft CLI %s", got, tc.want)
			}
		})
	}
}
