//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import "testing"

func TestH3366LinuxGlibcMmapPolicySelection(t *testing.T) {
    cases := []struct {
        rollback string
        env bool
        tunables string
        selected bool
    }{
        {"", false, "", true},
        {"0", false, "", false},
        {"", true, "", false},
        {"", false, "glibc.malloc.arena_max=4", true},
        {"", false, "glibc.malloc.arena_max=4:glibc.malloc.mmap_threshold=262144", false},
    }
    for _, c := range cases {
        if got := glibcMmapPolicySelected(c.rollback, c.env, c.tunables); got != c.selected {
            t.Fatalf("policy selection %+v got %v", c, got)
        }
    }
}
