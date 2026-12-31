//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

/*
#include <stdlib.h>
#if defined(__GLIBC__) && !defined(__ANDROID__)
#include <malloc.h>
static int wbd_glibc_fixed_mmap_threshold(void) {
    return mallopt(M_MMAP_THRESHOLD, 128 * 1024);
}
#else
static int wbd_glibc_fixed_mmap_threshold(void) {
    return -1;
}
#endif
*/
import "C"

import (
    "log"
    "os"
    "strings"
    "sync"
)

const glibcFixedMmapThreshold = 128 * 1024

func glibcMmapPolicySelected(rollback string, explicitThreshold bool, tunables string) bool {
    if rollback == "0" || explicitThreshold {
        return false
    }
    for _, tunable := range strings.Split(tunables, ":") {
        if strings.HasPrefix(tunable, "glibc.malloc.mmap_threshold=") {
            return false
        }
    }
    return true
}

var glibcMmapPolicyOnce sync.Once

// H3366: use the measured fixed large-allocation threshold once before
// opening native owners. glibc otherwise raises its mmap threshold as
// large allocations are released; later owner turns fragment the arenas.
// Directly mapped large chunks are returned by free. Keep existing arena
// count, allocator, FEC, TCP and idle-reclaim logic unchanged.
func configureLinuxGlibcMmapPolicy() {
    glibcMmapPolicyOnce.Do(func() {
        _, explicit := os.LookupEnv("MALLOC_MMAP_THRESHOLD_")
        if !glibcMmapPolicySelected(os.Getenv("WBD_LINUX_GLIBC_MMAP_POLICY"), explicit, os.Getenv("GLIBC_TUNABLES")) {
            return
        }
        rc := int(C.wbd_glibc_fixed_mmap_threshold())
        if rc >= 0 {
            log.Printf("H3366_LINUX_GLIBC_MMAP_POLICY threshold_bytes=%d applied=%d", glibcFixedMmapThreshold, rc)
        }
    })
}
