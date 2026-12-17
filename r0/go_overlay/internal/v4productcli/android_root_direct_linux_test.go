//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import "testing"

func TestAndroidCountryDirectRequiresOwnedScopeAndAbsolutePath(t *testing.T) {
	for _, path := range []string{"country.txt", "/tmp/../tmp/country.txt", "/tmp//country.txt"} {
		options := androidRootOptions{handle: 2, uid: 10102, countryIPv4File: path}
		if err := options.validate(); err == nil {
			t.Errorf("accepted noncanonical cold asset path %q", path)
		}
	}
	if err := (&androidRootOptions{handle: 2, countryIPv4File: "/tmp/country.txt"}).validate(); err == nil {
		t.Fatal("country direct route without an owned app")
	}
	if err := (&androidRootOptions{handle: 2, uid: 10102, countryIPv4File: "/tmp/country.txt", directText: "192.168.1.0/24"}).validate(); err != nil {
		t.Fatal(err)
	}
}
