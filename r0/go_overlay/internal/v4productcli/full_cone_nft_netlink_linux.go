//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"bytes"
	"encoding/binary"
	"errors"
	"fmt"
	"net"
	"net/netip"
	"time"

	"golang.org/x/sys/unix"
)

// nf_tables UAPI, linux/netfilter/nf_tables.h. Attribute and message IDs
// here are stable UAPI fields, not the nft CLI's private JSON vocabulary.
const (
	fcmGetTable = 1
	fcmDelTable = 2
	fcmGetSet   = 10
	fcmNewElem  = 12
	fcmGetElem  = 13
	fcmDelElem  = 14

	fcaTableName   = 1
	fcaTableHandle = 4
	fcaSetTable    = 1
	fcaSetName     = 2
	fcaSetKeyLen   = 5
	fcaSetTimeout  = 11

	fcaElemTable = 1
	fcaElemSet   = 2
	fcaElemList  = 3
	fcaListElem  = 1
	fcaElemKey   = 1
	fcaElemValue = 2
	fcaDataValue = 1
)

type fcNFTAttr struct {
	kind uint16
	data []byte
}

func fullConeNFTAttrs(data []byte) ([]fcNFTAttr, error) {
	var items []fcNFTAttr
	for len(data) > 0 {
		if len(data) < 4 {
			return nil, fmt.Errorf("short nf_tables attribute header")
		}
		n := int(binary.NativeEndian.Uint16(data))
		step := (n + 3) &^ 3
		if n < 4 || step > len(data) {
			return nil, fmt.Errorf("invalid nf_tables attribute size %d (available %d)", n, len(data))
		}
		items = append(items, fcNFTAttr{binary.NativeEndian.Uint16(data[2:]) & 0x3fff, data[4:n]})
		data = data[step:]
	}
	return items, nil
}

func fullConeNFTAttr(items []fcNFTAttr, kind uint16) []byte {
	for _, item := range items {
		if item.kind == kind {
			return item.data
		}
	}
	return nil
}

func fullConeNFTName(items []fcNFTAttr, kind uint16, name string) bool {
	return bytes.Equal(fullConeNFTAttr(items, kind), append([]byte(name), 0))
}

func fullConeNFTTableHandle(table string) (uint64, error) {
	rows, err := fcNFTQuery(fcNFTMessage{cmd: fcmGetTable, attrs: fcpString(fcaTableName, table)})
	if err != nil {
		return 0, err
	}
	if len(rows) != 1 {
		return 0, fmt.Errorf("expected one nf_tables IPv4 table %q, got %d", table, len(rows))
	}
	attrs, err := fullConeNFTAttrs(rows[0])
	if err != nil {
		return 0, err
	}
	handle := fullConeNFTAttr(attrs, fcaTableHandle)
	if !fullConeNFTName(attrs, fcaTableName, table) || len(handle) != 8 || binary.BigEndian.Uint64(handle) == 0 {
		return 0, fmt.Errorf("nf_tables IPv4 table name/handle readback invalid for %q", table)
	}
	return binary.BigEndian.Uint64(handle), nil
}

func fullConeNFTDeleteOwnedTable(table string, handle uint64) error {
	attrs := fcpString(fcaTableName, table)
	if handle != 0 {
		// An acknowledged handle addresses the original owned object, not
		// a name that might be re-used after administration removes it.
		attrs = append(attrs, fcpU64(fcaTableHandle, handle)...)
	}
	m := fcNFTMessage{cmd: fcmDelTable, attrs: attrs}
	err := fcNFTBatch([]fcNFTMessage{m})
	_, readErr := fullConeNFTTableHandle(table)
	if errors.Is(readErr, unix.ENOENT) {
		// Also handles concurrent exact removal and a lost final ACK.
		return nil
	}
	if readErr == nil {
		readErr = fmt.Errorf("nf_tables IPv4 table %q still exists after owned deletion", table)
	}
	return errors.Join(err, readErr)
}

func fullConeNFTNoCommit(err error) bool {
	var rejected *fcNFTRejected
	var unavailable *fcNFTUnavailable
	return errors.As(err, &rejected) || errors.As(err, &unavailable)
}

func fullConeNFTReconcileCreate(table string, err error) error {
	if fullConeNFTNoCommit(err) {
		return err
	}
	// Failed/unknown transport is not permission to try the other backend.
	// Try removing this freshly allocated random table only if observed.
	handle, readErr := fullConeNFTTableHandle(table)
	if readErr == nil {
		return errors.Join(err, fullConeNFTDeleteOwnedTable(table, handle))
	}
	if errors.Is(readErr, unix.ENOENT) {
		return err
	}
	return errors.Join(err, fmt.Errorf("could not reconcile private table %q: %w", table, readErr))
}

func fullConeNFTCheckActiveSet(table string) error {
	a := append(fcpString(fcaSetTable, table), fcpString(fcaSetName, "active")...)
	rows, err := fcNFTQuery(fcNFTMessage{cmd: fcmGetSet, attrs: a})
	if err != nil {
		return err
	}
	if len(rows) != 1 {
		return fmt.Errorf("expected one active nf_tables set in %q, got %d", table, len(rows))
	}
	fields, err := fullConeNFTAttrs(rows[0])
	if err != nil {
		return err
	}
	length := fullConeNFTAttr(fields, fcaSetKeyLen)
	timeout := fullConeNFTAttr(fields, fcaSetTimeout)
	if !fullConeNFTName(fields, fcaSetTable, table) || !fullConeNFTName(fields, fcaSetName, "active") ||
		len(length) != 4 || binary.BigEndian.Uint32(length) != 8 ||
		len(timeout) != 8 || binary.BigEndian.Uint64(timeout) != uint64(fullConeIdle/time.Millisecond) {
		return fmt.Errorf("active nf_tables IPv4 tuple/timeout readback did not match in %q", table)
	}
	return nil
}

func fullConeNFTKey(source netip.AddrPort) []byte {
	a := source.Addr().As4()
	key := make([]byte, 8)
	copy(key, a[:])
	binary.BigEndian.PutUint16(key[4:], source.Port())
	return key
}

func fullConeNFTPort(port uint16) []byte {
	return binary.BigEndian.AppendUint16(nil, port)
}

type fcNFTMapElement struct {
	set        string
	key, value []byte
}

func fullConeNFTMappingElements(source netip.AddrPort, external uint16) []fcNFTMapElement {
	key, ext, addr := fullConeNFTKey(source), fullConeNFTPort(external), source.Addr().As4()
	return []fcNFTMapElement{
		{"known", key, nil},
		{"external", key, ext},
		{"external_ports", ext, nil},
		{"inside_addr", ext, addr[:]},
		{"inside_port", ext, fullConeNFTPort(source.Port())},
	}
}

func fullConeNFTElement(table string, element fcNFTMapElement, cmd uint8) fcNFTMessage {
	key := fcpNested(fcaElemKey, fcpAttr(fcaDataValue, element.key))
	flags := uint16(0)
	if cmd == fcmNewElem {
		flags = unix.NLM_F_CREATE | unix.NLM_F_EXCL
		if element.value != nil {
			key = append(key, fcpNested(fcaElemValue, fcpAttr(fcaDataValue, element.value))...)
		}
	}
	a := append(fcpString(fcaElemTable, table), fcpString(fcaElemSet, element.set)...)
	a = append(a, fcpNested(fcaElemList, fcpNested(fcaListElem, key))...)
	return fcNFTMessage{cmd: cmd, flags: flags, attrs: a}
}

func fullConeNFTChangeMapping(table string, source netip.AddrPort, external uint16, add bool) error {
	cmd := uint8(fcmDelElem)
	if add {
		cmd = fcmNewElem
	}
	var batch []fcNFTMessage
	elements := fullConeNFTMappingElements(source, external)
	for _, el := range elements {
		batch = append(batch, fullConeNFTElement(table, el, cmd))
	}
	err := fcNFTBatch(batch)
	if !add && errors.Is(err, unix.ENOENT) {
		// If an earlier acknowledged-state read was lost, idempotent
		// expiration is safe only when *all* of this mapping is gone.
		for _, el := range elements {
			rows, readErr := fcNFTQuery(fullConeNFTElement(table, el, fcmGetElem))
			if !errors.Is(readErr, unix.ENOENT) {
				if readErr == nil {
					readErr = fmt.Errorf("%s has a remaining element (%d replies)", el.set, len(rows))
				}
				return errors.Join(err, readErr)
			}
		}
		return nil
	}
	return err
}

func fullConeNFTActive(table string) (map[netip.AddrPort]bool, error) {
	a := append(fcpString(fcaElemTable, table), fcpString(fcaElemSet, "active")...)
	rows, err := fcNFTQuery(fcNFTMessage{cmd: fcmGetElem, flags: unix.NLM_F_DUMP, attrs: a})
	if err != nil {
		return nil, err
	}
	return fullConeNFTDecodeActive(table, rows)
}

func fullConeNFTDecodeActive(table string, rows [][]byte) (map[netip.AddrPort]bool, error) {
	active := make(map[netip.AddrPort]bool)
	for _, row := range rows {
		attrs, err := fullConeNFTAttrs(row)
		if err != nil {
			return nil, err
		}
		if !fullConeNFTName(attrs, fcaElemTable, table) || !fullConeNFTName(attrs, fcaElemSet, "active") {
			return nil, fmt.Errorf("nf_tables active element outside requested set %q", table)
		}
		list, err := fullConeNFTAttrs(fullConeNFTAttr(attrs, fcaElemList))
		if err != nil {
			return nil, err
		}
		for _, entry := range list {
			if entry.kind != fcaListElem {
				return nil, fmt.Errorf("invalid nf_tables active element list")
			}
			fields, err := fullConeNFTAttrs(entry.data)
			if err != nil {
				return nil, err
			}
			keyAttrs, err := fullConeNFTAttrs(fullConeNFTAttr(fields, fcaElemKey))
			if err != nil {
				return nil, err
			}
			key := fullConeNFTAttr(keyAttrs, fcaDataValue)
			if len(key) != 8 || key[6] != 0 || key[7] != 0 || binary.BigEndian.Uint16(key[4:]) == 0 {
				return nil, fmt.Errorf("invalid nf_tables active IPv4 UDP tuple")
			}
			active[netip.AddrPortFrom(netip.AddrFrom4([4]byte(key[:4])), binary.BigEndian.Uint16(key[4:]))] = true
		}
	}
	return active, nil
}

func newFullConeNFTTable(table, tun, underlay string, inside netip.Prefix, outside netip.Addr, queue uint16) fullConeTableOps {
	var handle uint64
	remove := func() error { return fullConeNFTDeleteOwnedTable(table, handle) }
	return fullConeTableOps{
		backend: "nft-netlink",
		install: func() error {
			if err := fcNFTBatch(fullConeNFTProgram(table, tun, underlay, inside, outside, queue)); err != nil {
				return fmt.Errorf("install Full Cone UDP via nf_tables Netlink: %w", fullConeNFTReconcileCreate(table, err))
			}
			h, err := fullConeNFTTableHandle(table)
			handle = h
			if err == nil {
				err = fullConeNFTCheckActiveSet(table)
			}
			if err != nil {
				return errors.Join(fmt.Errorf("Full Cone UDP nf_tables readback: %w", err), remove())
			}
			return nil
		},
		mapping: func(source netip.AddrPort, external uint16, add bool) error {
			return fullConeNFTChangeMapping(table, source, external, add)
		},
		active: func() (map[netip.AddrPort]bool, error) { return fullConeNFTActive(table) },
		remove: remove,
	}
}

// Probe the actual published rule forms and tuple transaction in an owned
// temporary table. Its synthetic interface names are absent, so none of the
// probe chains can match data. The second result is diagnostic; the first
// says fallback is allowed only after known noncommit or verified removal.
func fullConeNFTProbeTable(table string) string { return "wbd_fc_probe_" + table[len("wbd_fc_"):] }

func fullConeNFTPreflight(table string, inside netip.Prefix, outside netip.Addr, queue uint16) (bool, error) {
	suffix := table[len("wbd_fc_"):]
	probeTable, tun, underlay := fullConeNFTProbeTable(table), "wbdfci"+suffix[:8], "wbdfco"+suffix[:8]
	interfaces, err := net.Interfaces()
	if err != nil {
		return true, fmt.Errorf("enumerate interfaces for dormant nf_tables probe: %w", err)
	}
	for _, iface := range interfaces {
		if iface.Name == tun || iface.Name == underlay {
			return true, fmt.Errorf("dormant nf_tables probe interface name in use")
		}
	}
	if err := fcNFTBatch(fullConeNFTProgram(probeTable, tun, underlay, inside, outside, queue)); err != nil {
		return fullConeNFTNoCommit(err), fullConeNFTReconcileCreate(probeTable, err)
	}
	handle, check := fullConeNFTTableHandle(probeTable)
	if check == nil {
		check = fullConeNFTCheckActiveSet(probeTable)
	}
	if check == nil {
		check = fullConeNFTChangeMapping(probeTable, netip.AddrPortFrom(inside.Addr(), 1), 1, true)
	}
	if check == nil {
		_, check = fullConeNFTActive(probeTable)
	}
	if remove := fullConeNFTDeleteOwnedTable(probeTable, handle); remove != nil {
		return false, errors.Join(check, fmt.Errorf("remove dormant nf_tables probe: %w", remove))
	}
	return check != nil, check
}
