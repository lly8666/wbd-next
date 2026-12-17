//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"crypto/sha256"
	"fmt"
	"io"
	"net/netip"
	"os"
	"path/filepath"
	"strings"

	"github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
	"golang.org/x/sys/unix"
)

// The authorized launcher supplies its verified packaged/offline APNIC
// snapshot. This cold input is not downloaded, refreshed or treated as a
// DNS/domain mode. The same authenticated UID journal owns all extra throws.
func androidCountryDirect(path string, manual []string, peer netip.Addr) (effective []string, id string, err error) {
	if path == "" {
		return manual, "", nil
	}
	if !filepath.IsAbs(path) || filepath.Clean(path) != path {
		return nil, "", fmt.Errorf("Android country IPv4 snapshot requires a canonical absolute file")
	}
	fd, err := unix.Open(path, unix.O_RDONLY|unix.O_CLOEXEC|unix.O_NOFOLLOW|unix.O_NONBLOCK, 0)
	if err != nil {
		return nil, "", fmt.Errorf("open Android country IPv4 snapshot: %w", err)
	}
	f := os.NewFile(uintptr(fd), "country-ipv4-snapshot")
	defer f.Close()
	st, err := f.Stat()
	if err != nil || !st.Mode().IsRegular() || st.Size() < 1 || st.Size() > rootjournal.MaxCountryIPv4SnapshotBytes {
		return nil, "", fmt.Errorf("invalid Android country IPv4 snapshot file")
	}
	data, err := io.ReadAll(io.LimitReader(f, rootjournal.MaxCountryIPv4SnapshotBytes+1))
	if err != nil {
		return nil, "", fmt.Errorf("read Android country IPv4 snapshot: %w", err)
	}
	var peer4 string
	if peer.Is4() {
		peer4 = peer.String()
	}
	effective, err = rootjournal.MergeCountryDirectCIDRs(manual, string(data), peer4)
	if err != nil {
		return nil, "", fmt.Errorf("invalid Android country IPv4 snapshot: %w", err)
	}
	// A new authenticated generation must re-apply an actually changed
	// cold snapshot, but ordering/duplicates never change route identity.
	sum := sha256.Sum256([]byte(strings.Join(effective, "\n")))
	return effective, fmt.Sprintf("%x", sum), nil
}
