//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"reflect"
	"testing"
	"time"
)

func TestAndroidOwnedRootOptions(t *testing.T) {
	grouped := androidRootOptions{handle: 775, groupText: "10303,10101", directText: "192.0.2.0/24"}
	if err := grouped.validate(); err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(grouped.group, []int{10101, 10303}) {
		t.Fatal(grouped.group)
	}
	for _, test := range []androidRootOptions{
		{uid: 10101}, {handle: 775, uid: 0, groupText: "1000"},
		{handle: 775, uid: 10101, groupText: "10102,10103"},
		{handle: 775, all: true, uid: 10101, exclusionsText: "10103,10104"},
		{handle: 775, all: true}, {handle: 775, groupText: "10101,10101"},
		{handle: 775, uid: 10101, exclusionsText: "10101,10102"},
	} {
		if err := test.validate(); err == nil {
			t.Fatalf("bad Android routing input accepted: %+v", test)
		}
	}
}

func TestAndroidPostAuthLine(t *testing.T) {
	const start = "V4_PUBLIC_ANDROID_POSTAUTH_STAGE role=client phase=NATIVE_LOOP outcome=begin elapsed_ms=0"
	const maxWait = "V4_PUBLIC_ANDROID_POSTAUTH_STAGE role=client phase=UID_APPLY outcome=fail elapsed_ms=600000"
	for _, tc := range []struct {
		phase, outcome, want string
		elapsed time.Duration
	}{
		{"NATIVE_LOOP", "begin", start, 27 * time.Second},
		{"UID_APPLY", "fail", maxWait, 40 * time.Minute},
		{"NATIVE_LOOP other=data", "ok", "", time.Second},
		{"NATIVE_LOOP", "fail secret=fixture", "", time.Second},
	} {
		line, ok := androidPostAuthLine(tc.phase, tc.outcome, tc.elapsed)
		if line != tc.want || ok != (tc.want != "") {
			t.Fatalf("unexpected fixed-stage emission for phase/outcome test: ok=%t", ok)
		}
	}
}
