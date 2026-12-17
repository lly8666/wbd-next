//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"bytes"
	"encoding/binary"
	"errors"
	"net/netip"
	"testing"

	"golang.org/x/sys/unix"
)

func TestFullConeQueueConfigAndVerdicts(t *testing.T) {
	const number = 0x3456
	b := fcqConfigRequest(number, 7)
	msg, err := fcqReadMessage(b)
	if err != nil || msg.Header.Seq != 7 || msg.Header.Type != 0x302 ||
		binary.NativeEndian.Uint16(b[6:8]) != unix.NLM_F_REQUEST|unix.NLM_F_ACK {
		t.Fatalf("CONFIG header: %#v %v", msg, err)
	}
	want := []byte{0, 0, 0x34, 0x56, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 68, 2, 0, 0, 0}
	for _, h := range []struct {
		offset, length, typ uint16
	}{{4, 8, 1}, {12, 9, 2}} {
		binary.NativeEndian.PutUint16(want[h.offset:], h.length)
		binary.NativeEndian.PutUint16(want[h.offset+2:], h.typ)
	}
	if !bytes.Equal(msg.Data, want) {
		t.Fatalf("CONFIG body: got %x want %x", msg.Data, want)
	}

	for _, accept := range []bool{false, true} {
		b := fcqVerdictRequest(number, 0x12a0b0c0, accept)
		msg, err := fcqReadMessage(b)
		if err != nil || msg.Header.Type != 0x301 || binary.NativeEndian.Uint16(b[6:8]) != unix.NLM_F_REQUEST {
			t.Fatalf("VERDICT header: %#v %v", msg, err)
		}
		want := []byte{0, 0, 0x34, 0x56, 0, 0, 0, 0, 0, 0, 0, 0, 0x12, 0xa0, 0xb0, 0xc0}
		binary.NativeEndian.PutUint16(want[4:], 12)
		binary.NativeEndian.PutUint16(want[6:], 2)
		if accept {
			want[11] = 1
		}
		if !bytes.Equal(msg.Data, want) {
			t.Fatalf("VERDICT accept=%t: got %x want %x", accept, msg.Data, want)
		}
	}

	ack := make([]byte, 4+unix.NLMSG_HDRLEN)
	if err := fcqAck(ack); err != nil {
		t.Fatal(err)
	}
	busy := -int32(unix.EBUSY)
	binary.NativeEndian.PutUint32(ack, uint32(busy))
	if err := fcqAck(ack); !errors.Is(err, unix.EBUSY) {
		t.Fatalf("wanted kernel EBUSY, got %v", err)
	}
	if err := fcqAck(ack[:4]); err == nil {
		t.Fatal("truncated ack was accepted")
	}
}

func fcqTestUDP(ihl, size int) []byte {
	p := make([]byte, size)
	p[0] = byte(0x40 | ihl/4)
	binary.BigEndian.PutUint16(p[2:], uint16(size))
	binary.BigEndian.PutUint16(p[6:], 0x4000) // DF is permitted.
	p[9] = 17
	copy(p[12:16], []byte{10, 66, 0, 129})
	copy(p[16:20], []byte{198, 18, 77, 3})
	binary.BigEndian.PutUint16(p[ihl:], 45820)
	binary.BigEndian.PutUint16(p[ihl+2:], 45912)
	binary.BigEndian.PutUint16(p[ihl+4:], uint16(size-ihl))
	return p
}

func fcqTestPacket(number uint16, family byte, id uint32, payload []byte, size uint32) []byte {
	b := fcqMessage(fcqPacket, 0, 0, number)
	b[unix.NLMSG_HDRLEN] = family
	var header [7]byte
	binary.BigEndian.PutUint32(header[:], id)
	binary.BigEndian.PutUint16(header[4:], 0x0800)
	header[6] = 2
	b = fcqAppendAttr(b, fcqPacketHeader, header[:])
	if size != 0 {
		var caplen [4]byte
		binary.BigEndian.PutUint32(caplen[:], size)
		b = fcqAppendAttr(b, fcqCaptureLength, caplen[:])
	}
	b = fcqAppendAttr(b, fcqPayload, payload)
	// nfqnl_build_packet_message attaches the final payload via
	// skb_zerocopy, which does not append attribute alignment padding.
	return fcqFinish(b[:len(b)-((-len(payload))&3)])
}

func TestFullConeQueuePacketSource(t *testing.T) {
	const number = 0x2451
	want := netip.MustParseAddrPort("10.66.0.129:45820")
	for _, tc := range []struct {
		name string
		data []byte
		size uint32
	}{
		{"short unpadded payload", fcqTestUDP(20, 29), 0},
		{"max IHL and bounded copy", fcqTestUDP(60, 1300)[:68], 1300},
	} {
		t.Run(tc.name, func(t *testing.T) {
			b := fcqTestPacket(number, unix.AF_INET, 0, tc.data, tc.size)
			msg, err := fcqReadMessage(b)
			if err != nil || msg.Header.Type != 0x300 {
				t.Fatalf("packet framing: %#v %v", msg, err)
			}
			id, src, err := fcqReadPacket(msg.Data, number)
			if err != nil || id != 0 || src != want {
				t.Fatalf("packet source: id=%d src=%v err=%v", id, src, err)
			}
		})
	}
}

func TestFullConeQueueInvalidPacketGetsDropID(t *testing.T) {
	const (
		number = 0x2451
		id     = 0xdeadbeef
	)
	for _, tc := range []struct {
		name   string
		offset int
		value  byte
	}{
		{"wrong IP version", 0, 0x65},
		{"IHL too small", 0, 0x44},
		{"IHL out of copy", 0, 0x4f},
		{"bad IP length", 3, 100},
		{"first fragment with more", 6, 0x20},
		{"non-first fragment", 7, 1},
		{"not UDP", 9, 6},
		{"UDP length exceeds IP", 25, 50},
		{"UDP length less than header", 25, 7},
	} {
		t.Run(tc.name, func(t *testing.T) {
			p := fcqTestUDP(20, 29)
			p[tc.offset] = tc.value
			b := fcqTestPacket(number, unix.AF_INET, id, p, 0)
			got, src, err := fcqReadPacket(b[unix.NLMSG_HDRLEN:], number)
			if got != id || src.IsValid() || err != nil {
				t.Fatalf("invalid packet: id=%08x src=%v err=%v", got, src, err)
			}
		})
	}
	for _, tc := range []struct {
		p      []byte
		family byte
		caplen uint32
	}{
		{fcqTestUDP(20, 29), unix.AF_INET6, 0},
		{fcqTestUDP(20, 29), unix.AF_INET, 22},
		{fcqTestUDP(20, 29)[:28], unix.AF_INET, 0},
		{nil, unix.AF_INET, 0},
	} {
		b := fcqTestPacket(number, tc.family, id, tc.p, tc.caplen)
		got, src, err := fcqReadPacket(b[unix.NLMSG_HDRLEN:], number)
		if got != id || src.IsValid() || err != nil {
			t.Fatalf("invalid packet: id=%08x src=%v err=%v", got, src, err)
		}
	}
	for _, port := range []int{20, 22} {
		p := fcqTestUDP(20, 29)
		binary.BigEndian.PutUint16(p[port:], 0)
		if src := fcqUDPSource(p, uint32(len(p))); src.IsValid() {
			t.Fatalf("invalid zero UDP port at %d returned %v", port, src)
		}
	}
}

func TestFullConeQueueRejectsBrokenFraming(t *testing.T) {
	const number = 0x2451
	b := fcqTestPacket(number, unix.AF_INET, 1, fcqTestUDP(20, 29), 0)
	if _, err := fcqReadMessage(b[:len(b)-1]); err == nil {
		t.Fatal("short netlink message was accepted")
	}
	b = b[unix.NLMSG_HDRLEN:]
	if _, _, err := fcqReadPacket(b, number+1); err == nil {
		t.Fatal("unexpected queue number was accepted")
	}
	if _, _, err := fcqReadPacket(b[:4], number); err == nil {
		t.Fatal("missing packet ID was accepted")
	}
	if _, _, err := fcqReadPacket(b[:len(b)-1], number); err == nil {
		t.Fatal("truncated packet attribute was accepted")
	}
	binary.NativeEndian.PutUint16(b[4:], 3)
	if _, _, err := fcqReadPacket(b, number); err == nil {
		t.Fatal("short attribute length was accepted")
	}
}
