//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"reflect"
	"testing"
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
