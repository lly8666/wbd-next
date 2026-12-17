//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"bytes"
	"net/netip"
	"testing"
)

func TestFullConeNFTDirectMappingWire(t *testing.T) {
	source := netip.MustParseAddrPort("10.66.0.2:4660")
	const external = 41394
	key, port := []byte{10, 66, 0, 2, 0x12, 0x34, 0, 0}, []byte{0xa1, 0xb2}
	rows := fullConeNFTMappingElements(source, external)
	want := []fcNFTMapElement{
		{"known", key, nil}, {"external", key, port}, {"external_ports", port, nil},
		{"inside_addr", port, []byte{10, 66, 0, 2}}, {"inside_port", port, []byte{0x12, 0x34}},
	}
	if len(rows) != len(want) {
		t.Fatalf("owned element count %d", len(rows))
	}
	for i, w := range want {
		got := rows[i]
		if got.set != w.set || !bytes.Equal(got.key, w.key) || !bytes.Equal(got.value, w.value) {
			t.Fatalf("element %d = %+v, want %+v", i, got, w)
		}
	}
}

func TestFullConeNFTDirectActiveReadback(t *testing.T) {
	source := netip.MustParseAddrPort("10.66.0.2:4660")
	const table = "wbd_fc_test"
	row := func(t string, key []byte) []byte {
		a := append(fcpString(fcaElemTable, t), fcpString(fcaElemSet, "active")...)
		return append(a, fcpNested(fcaElemList, fcpNested(fcaListElem, fcpNested(fcaElemKey, fcpAttr(fcaDataValue, key))))...)
	}
	active, err := fullConeNFTDecodeActive(table, [][]byte{row(table, fullConeNFTKey(source))})
	if err != nil || len(active) != 1 || !active[source] {
		t.Fatalf("active IPv4 UDP tuple: %v: %v", active, err)
	}
	for _, bad := range [][]byte{row("another_table", fullConeNFTKey(source)), row(table, []byte{1}), row(table, []byte{10, 66, 0, 2, 0, 0, 0, 0})} {
		if _, err := fullConeNFTDecodeActive(table, [][]byte{bad}); err == nil {
			t.Fatal("an unexpected or invalid tuple must not be treated as active")
		}
	}
	if active, err := fullConeNFTDecodeActive(table, nil); len(active) != 0 || err != nil {
		t.Fatalf("empty kernel dump: %v: %v", active, err)
	}
}
