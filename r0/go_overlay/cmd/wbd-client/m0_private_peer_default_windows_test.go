//go:build windows && wbd_v4_embedded_go

package main

import "testing"

func TestPrivatePeerTCPWindowsDefault(t *testing.T) {
	t.Setenv("WBD_PLAN029_NATIVE_V3_TRIAL", "0")
	primary := m0NativeV4Options{PrivatePeerTCP: true, AutoLease: true, TLSVerifyServer: true, RouteMode: "all"}
	split := primary
	split.SplitEnable = true
	split.RouteMode = "bypass-lan"
	unverified := primary
	unverified.TLSVerifyServer = false
	forced := split
	forced.PrivatePeerTCPExplicit = true
	disabled := primary
	disabled.PrivatePeerTCP = false
	disabled.PrivatePeerTCPExplicit = true
	for _, tc := range []struct {
		name    string
		input   m0NativeV4Options
		env     bool
		want    string
		invalid bool
	}{
		{"normal default", primary, false, "auto", false},
		{"honor split", split, false, "0", false},
		{"old no verify", unverified, false, "0", false},
		{"explicit disable wins", disabled, true, "0", false},
		{"strict flag retains routing requirement", forced, false, "", true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			got, err := m0WindowsPrivatePeerMode(tc.input, tc.env)
			if (err != nil) != tc.invalid || got != tc.want {
				t.Fatalf("got %q %v; want %q invalid=%v", got, err, tc.want, tc.invalid)
			}
		})
	}
}
