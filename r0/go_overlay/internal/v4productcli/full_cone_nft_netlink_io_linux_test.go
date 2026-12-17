//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"bytes"
	"crypto/rand"
	"encoding/binary"
	"errors"
	"fmt"
	"net"
	"os"
	"testing"

	"golang.org/x/sys/unix"
)

func fcNFTTestFrame(typ, flags uint16, seq uint32, payload []byte) []byte {
	b := make([]byte, (unix.NLMSG_HDRLEN+len(payload)+3)&^3)
	binary.NativeEndian.PutUint32(b, uint32(unix.NLMSG_HDRLEN+len(payload)))
	binary.NativeEndian.PutUint16(b[4:], typ)
	binary.NativeEndian.PutUint16(b[6:], flags)
	binary.NativeEndian.PutUint32(b[8:], seq)
	copy(b[unix.NLMSG_HDRLEN:], payload)
	return b
}

func fcNFTTestACK(typ uint16, seq uint32, status unix.Errno) []byte {
	b := make([]byte, 4+unix.NLMSG_HDRLEN)
	binary.NativeEndian.PutUint32(b, uint32(-int32(status)))
	binary.NativeEndian.PutUint32(b[4:], fcNFTHeaderSize)
	binary.NativeEndian.PutUint16(b[8:], typ)
	binary.NativeEndian.PutUint32(b[12:], seq)
	return fcNFTTestFrame(unix.NLMSG_ERROR, unix.NLM_F_CAPPED, seq, b)
}

func fcNFTTestReceive(datagrams ...[]byte) func() ([]byte, error) {
	return func() ([]byte, error) {
		if len(datagrams) == 0 {
			return nil, unix.ETIMEDOUT
		}
		d := datagrams[0]
		datagrams = datagrams[1:]
		return d, nil
	}
}

func TestFullConeNFTNetlinkWireAndACKs(t *testing.T) {
	wire, req, err := fcNFTBatchWire([]fcNFTMessage{
		{cmd: 0, flags: unix.NLM_F_CREATE, attrs: []byte{4, 0, 1, 0}},
		{cmd: 9, flags: unix.NLM_F_EXCL},
	})
	if err != nil || len(req) != 4 {
		t.Fatalf("batch construction: %v", err)
	}
	n := 0
	if err := fcNFTWalk(wire, func(f fcNFTFrame) error {
		i := n
		n++
		if f.typ != req[i] || f.seq != uint32(i+1) || f.flags&unix.NLM_F_REQUEST == 0 || f.payload[1] != 0 {
			t.Fatalf("bad request header %d: %#v", i, f)
		}
		delimiter := i == 0 || i == len(req)-1
		if delimiter {
			if f.payload[0] != unix.AF_UNSPEC || binary.BigEndian.Uint16(f.payload[2:]) != fcNFTSubsystem {
				t.Fatalf("bad batch delimiter %d: %#v", i, f)
			}
		} else if f.payload[0] != unix.AF_INET || binary.BigEndian.Uint16(f.payload[2:]) != 0 || f.flags&unix.NLM_F_ACK == 0 {
			t.Fatalf("bad IPv4 operation %d: %#v", i, f)
		}
		return nil
	}); err != nil || n != 4 {
		t.Fatalf("batch framing: checked %d %v", n, err)
	}
	ack2 := fcNFTTestACK(req[1], 2, 0)
	ack3 := fcNFTTestACK(req[2], 3, 0)
	if err := fcNFTBatchAcks(req, fcNFTTestReceive(append(append([]byte(nil), ack3...), ack2...))); err != nil {
		t.Fatalf("out-of-order/coalesced acknowledgements: %v", err)
	}
	var rejected *fcNFTRejected
	if err := fcNFTBatchAcks(req, fcNFTTestReceive(ack2, ack2)); !errors.Is(err, unix.ETIMEDOUT) || errors.As(err, &rejected) {
		t.Fatalf("duplicate ACK masked a missing operation: %v", err)
	}
	for _, seq := range []uint32{1, 2, 4} {
		err = fcNFTBatchAcks(req, fcNFTTestReceive(fcNFTTestACK(req[seq-1], seq, unix.EOPNOTSUPP)))
		if !errors.As(err, &rejected) || !errors.Is(err, unix.EOPNOTSUPP) {
			t.Fatalf("kernel rejection for seq=%d was not preserved: %v", seq, err)
		}
	}
	malformed := fcNFTTestACK(req[1], 2, unix.ENOENT)
	binary.NativeEndian.PutUint32(malformed[unix.NLMSG_HDRLEN+12:], 9)
	if err := fcNFTBatchAcks(req, fcNFTTestReceive(malformed)); err == nil || errors.As(err, &rejected) {
		t.Fatalf("unrelated echoed ACK classified as rejection: %v", err)
	}
	if _, _, err := fcNFTBatchWire(make([]fcNFTMessage, fcNFTMaxOps+1)); err == nil {
		t.Fatal("oversized operation count")
	}
	if _, _, err := fcNFTBatchWire([]fcNFTMessage{{attrs: make([]byte, fcNFTMaxBatch)}}); err == nil {
		t.Fatal("oversized datagram")
	}
}

func TestFullConeNFTNetlinkQueryFraming(t *testing.T) {
	typ := fcNFTType(1)
	ack := fcNFTTestACK(typ, 1, 0)
	makeReply := func(flags uint16, value byte) []byte {
		return fcNFTAppendMessage(nil, fcNFTType(0), flags, 1, unix.AF_INET, 0, []byte{value})
	}
	one := makeReply(0, 9)
	got, err := fcNFTReadQuery(typ, false, fcNFTTestReceive(ack, one))
	if err != nil || len(got) != 1 || !bytes.Equal(got[0], []byte{9}) {
		t.Fatalf("single query lost data or included nfgenmsg: %v %v", got, err)
	}
	one[fcNFTHeaderSize] = 12
	if got[0][0] != 9 {
		t.Fatal("query result aliases receive buffer")
	}
	done := fcNFTTestFrame(unix.NLMSG_DONE, unix.NLM_F_MULTI, 1, make([]byte, 4))
	got, err = fcNFTReadQuery(typ, true, fcNFTTestReceive(makeReply(unix.NLM_F_MULTI, 1), makeReply(unix.NLM_F_MULTI, 2), done))
	if err != nil || len(got) != 2 || !bytes.Equal(got[0], []byte{1}) || !bytes.Equal(got[1], []byte{2}) {
		t.Fatalf("multipart query lost a row: %v %v", got, err)
	}
	got, err = fcNFTReadQuery(typ, true, fcNFTTestReceive(makeReply(unix.NLM_F_MULTI, 1), makeReply(unix.NLM_F_MULTI|unix.NLM_F_DUMP_INTR, 2)))
	var rejected *fcNFTRejected
	if got != nil || !errors.Is(err, unix.EINTR) || errors.As(err, &rejected) {
		t.Fatalf("interrupted dump should discard all rows: %v %v", got, err)
	}
	if _, err := fcNFTReadQuery(typ, false, fcNFTTestReceive(fcNFTTestACK(typ, 1, unix.ENOENT))); !errors.Is(err, unix.ENOENT) || !errors.As(err, &rejected) {
		t.Fatalf("specific GET rejection: %v", err)
	}
	if _, err := fcNFTReadQuery(typ, true, fcNFTTestReceive(done[:len(done)-1])); err == nil || errors.As(err, &rejected) {
		t.Fatalf("malformed framing was accepted or misclassified: %v", err)
	}
}

// Kept opt-in so ordinary build jobs cannot mutate even a test table in
// their current network namespace. Run this only through private unshare.
func TestFullConeNFTNetlinkPrivateKernel(t *testing.T) {
	hostNamespace := os.Getenv("WBD_FULL_CONE_NETLINK_IO_HOST_NETNS")
	if hostNamespace == "" {
		t.Skip("private kernel smoke requires an explicit parent netns identifier")
	}
	current, err := os.Readlink("/proc/self/ns/net")
	if err != nil || current == hostNamespace {
		t.Fatalf("refusing kernel smoke in parent network namespace: %q %v", current, err)
	}
	ifaces, err := net.Interfaces()
	if err != nil || len(ifaces) != 1 || ifaces[0].Name != "lo" {
		t.Fatalf("refusing kernel smoke outside an empty network namespace: %v %v", ifaces, err)
	}
	var suffix [6]byte
	if _, err := rand.Read(suffix[:]); err != nil {
		t.Fatal(err)
	}
	name := fmt.Sprintf("wbd_nlio_%x", suffix)

	appendAttr := func(b []byte, id uint16, payload []byte) []byte {
		n := 4 + len(payload)
		a := make([]byte, (n+3)&^3)
		binary.NativeEndian.PutUint16(a, uint16(n))
		binary.NativeEndian.PutUint16(a[2:], id)
		copy(a[4:], payload)
		return append(b, a...)
	}
	stringAttr := func(b []byte, id uint16, s string) []byte {
		return appendAttr(b, id, append([]byte(s), 0))
	}
	u32Attr := func(b []byte, id uint16, v uint32) []byte {
		var data [4]byte
		binary.BigEndian.PutUint32(data[:], v)
		return appendAttr(b, id, data[:])
	}
	tableName := stringAttr(nil, 1, name)
	setName := stringAttr(stringAttr(nil, 1, name), 2, "members")
	setAttrs := u32Attr(u32Attr(u32Attr(append([]byte(nil), setName...), 4, 0), 5, 4), 10, 1)
	flags := uint16(unix.NLM_F_CREATE | unix.NLM_F_EXCL)
	newTable := fcNFTMessage{cmd: 0, flags: flags, attrs: tableName}
	newSet := fcNFTMessage{cmd: 9, flags: flags, attrs: setAttrs}
	getTable := fcNFTMessage{cmd: 1, attrs: tableName}
	getSet := fcNFTMessage{cmd: 10, attrs: setName}
	delTable := fcNFTMessage{cmd: 2, attrs: tableName}
	if _, err := fcNFTQuery(getTable); !errors.Is(err, unix.ENOENT) {
		t.Fatalf("missing table before any install: %v", err)
	}
	defer func() {
		if err := fcNFTBatch([]fcNFTMessage{delTable}); err != nil && !errors.Is(err, unix.ENOENT) {
			t.Errorf("cleanup of private test table: %v", err)
		}
	}()
	if err := fcNFTBatch([]fcNFTMessage{newTable, newSet}); err != nil {
		t.Fatalf("kernel batch table+set: %v", err)
	}
	if rows, err := fcNFTQuery(getTable); err != nil || len(rows) != 1 || !bytes.Contains(rows[0], []byte(name)) {
		t.Fatalf("kernel single GETTABLE rows=%d: %v", len(rows), err)
	}
	if rows, err := fcNFTQuery(getSet); err != nil || len(rows) != 1 || !bytes.Contains(rows[0], []byte("members")) {
		t.Fatalf("kernel single GETSET rows=%d: %v", len(rows), err)
	}
	if rows, err := fcNFTQuery(fcNFTMessage{cmd: 10, flags: unix.NLM_F_DUMP, attrs: stringAttr(nil, 1, name)}); err != nil || len(rows) != 1 || !bytes.Contains(rows[0], []byte("members")) {
		t.Fatalf("kernel multipart GETSET rows=%d: %v", len(rows), err)
	}
	if err := fcNFTBatch([]fcNFTMessage{delTable}); err != nil {
		t.Fatalf("kernel delete of table+set: %v", err)
	}
	var rejected *fcNFTRejected
	if err := fcNFTBatch([]fcNFTMessage{newTable, newSet, newTable}); !errors.Is(err, unix.EEXIST) || !errors.As(err, &rejected) {
		t.Fatalf("duplicate after two valid ops did not reject atomic batch: %v", err)
	}
	if rows, err := fcNFTQuery(getTable); len(rows) != 0 || !errors.Is(err, unix.ENOENT) {
		t.Fatalf("failed batch was not rolled back: rows=%d err=%v", len(rows), err)
	}
	t.Log("confirmed IPv4 atomic creation, single/multipart query, removal, and rollback on kernel EEXIST")
}
