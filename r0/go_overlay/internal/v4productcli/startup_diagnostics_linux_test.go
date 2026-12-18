//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"errors"
	"fmt"
	"testing"
)

func TestAndroidStartupDiagnosticLabelsNeverCopyCause(t *testing.T) {
	cause := errors.New("private operating system detail")
	wrapped := fmt.Errorf("additional internal detail: %w", startupFault("MARKED_ROUTE_SOURCE", cause))
	if startupClass(wrapped, "OTHER") != "MARKED_ROUTE_SOURCE" || !errors.Is(wrapped, cause) {
		t.Fatal("known category or existing error chain lost")
	}
	for text, want := range map[string]string{
		"IPv6 outer-mtu must be 1280..1500":                            "MTU",
		"invalid password-file: ABCDE":                                 "PASSWORD_FILE",
		"peer-ip must be native unicast":                               "PEER_ADDRESS",
		"arbitrary details including private address and key material": "OTHER",
	} {
		if got := androidArgumentClass(errors.New(text)); got != want {
			t.Fatalf("class %q != %q", got, want)
		}
	}
}
