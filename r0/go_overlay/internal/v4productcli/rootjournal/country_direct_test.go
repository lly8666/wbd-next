package rootjournal

import (
	"fmt"
	"reflect"
	"strings"
	"testing"
)

func TestCountryDirectMergePreservesManualLimitAndPeerException(t *testing.T) {
	manual := []string{"192.168.9.0/24", "203.0.113.9/32"}
	snapshot := "198.18.10.0/24\n198.18.9.0/24\n\r\n198.18.9.0/24\t203.0.113.9/32\n"
	got, err := MergeCountryDirectCIDRs(manual, snapshot, "203.0.113.9")
	want := []string{"192.168.9.0/24", "198.18.10.0/24", "198.18.9.0/24"}
	if err != nil || !reflect.DeepEqual(got, want) {
		t.Fatalf("got %v, err %v, want %v", got, err, want)
	}
	if !validDirectCIDRs(got, "203.0.113.9") {
		t.Fatal("merged list does not pass the exact journal contract")
	}
	many := make([]string, MaxDirectIPv4CIDRs+1)
	for i := range many {
		many[i] = fmt.Sprintf("192.168.%d.0/24", i)
	}
	if _, err := MergeCountryDirectCIDRs(many, snapshot, ""); err == nil {
		t.Fatal("country asset bypassed manual prefix limit")
	}
	for _, invalid := range []string{"", "0.0.0.0/0", "fd42::/64", "198.18.9.5/24", strings.Repeat(" ", MaxCountryIPv4SnapshotBytes+1), strings.Repeat("198.18.9.0/24\n", MaxCountryIPv4CIDRs+1)} {
		if _, err := MergeCountryDirectCIDRs(nil, invalid, ""); err == nil {
			t.Errorf("accepted invalid asset with %d bytes", len(invalid))
		}
	}
}

func TestCountryDirectKernelBatchUsesOnlyOwnedTable(t *testing.T) {
	prefixes, err := MergeCountryDirectCIDRs([]string{"192.168.9.0/24"}, "198.18.9.0/24\n198.18.10.0/24", "")
	if err != nil {
		t.Fatal(err)
	}
	var calls [][][]string
	batch := func(rows [][]string) error {
		calls = append(calls, rows)
		return nil
	}
	if err := changeDirectRoutes(nil, batch, "add", prefixes, nil); err != nil {
		t.Fatal(err)
	}
	if err := changeDirectRoutes(nil, batch, "del", prefixes, []bool{true, false, true}); err != nil {
		t.Fatal(err)
	}
	want := [][][]string{
		{{"-4", "route", "add", "throw", "192.168.9.0/24", "table", "19842"},
			{"-4", "route", "add", "throw", "198.18.10.0/24", "table", "19842"},
			{"-4", "route", "add", "throw", "198.18.9.0/24", "table", "19842"}},
		{{"-4", "route", "del", "throw", "192.168.9.0/24", "table", "19842"},
			{"-4", "route", "del", "throw", "198.18.9.0/24", "table", "19842"}},
	}
	if !reflect.DeepEqual(calls, want) {
		t.Fatalf("route batches = %v", calls)
	}
}
