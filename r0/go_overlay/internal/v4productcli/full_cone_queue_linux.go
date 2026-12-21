//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"encoding/binary"
	"errors"
	"fmt"
	"net/netip"
	"sync"
	"syscall"
	"time"

	"golang.org/x/sys/unix"
)

// Linux UAPI linux/netfilter/{nfnetlink,nfnetlink_queue}.h. Netlink headers
// and attribute headers are native endian; nfnetlink fields are big endian.
const (
	fcqPacket  = 3<<8 | 0
	fcqVerdict = 3<<8 | 1
	fcqConfig  = 3<<8 | 2

	fcqPacketHeader  = 1
	fcqVerdictHeader = 2
	fcqPayload       = 10
	fcqCaptureLength = 13
	fcqConfigCommand = 1
	fcqConfigParams  = 2

	fcqBind       = 1
	fcqCopyPacket = 2
	fcqCopyLength = 60 + 8 // IPv4 with maximum options plus UDP header.
	fcqCopyFull   = 65531  // Maximum Linux netlink payload attribute (u16 length minus header).
	fcqDrop       = 0
	fcqAccept     = 1
	fcqRepeat     = 4
)

// The socket owns exactly one queue in the current network namespace. Closing
// it releases the binding and queued packets, without any global PF unbind.
type fullConeQueue struct {
	fd, wake      int
	number        uint16
	copyLen       uint32
	resumeOnDrops bool // server header queue shares the full-copy pressure policy

	mu        sync.Mutex
	done      chan struct{}
	closed    bool
	closeOnce sync.Once
	closeErr  error
}

// Bind and set packet copy parameters in a single acknowledged transaction.
// The caller can install the owned queue rule only after this succeeds.
func openFullConeQueue(number uint16) (*fullConeQueue, error) {
	return openFullConeQueueRange(number, fcqCopyLength)
}

func openFullConeQueueRange(number uint16, copyLen uint32) (*fullConeQueue, error) {
	fd, err := unix.Socket(unix.AF_NETLINK, unix.SOCK_RAW|unix.SOCK_CLOEXEC|unix.SOCK_NONBLOCK, unix.NETLINK_NETFILTER)
	if err != nil {
		return nil, fmt.Errorf("open NFQUEUE: %w", err)
	}
	wake, err := unix.Eventfd(0, unix.EFD_CLOEXEC|unix.EFD_NONBLOCK)
	if err != nil {
		unix.Close(fd)
		return nil, fmt.Errorf("open NFQUEUE Stop event: %w", err)
	}
	q := &fullConeQueue{fd: fd, wake: wake, number: number, copyLen: copyLen}
	if copyLen == fcqCopyFull {
		// The iptables fallback receives data, not just cold tuple headers.
		if err := unix.SetsockoptInt(fd, unix.SOL_SOCKET, unix.SO_RCVBUF, 1024*1024); err != nil {
			q.Close()
			return nil, fmt.Errorf("set NFQUEUE receive buffer: %w", err)
		}
	}
	if err := unix.Bind(fd, &unix.SockaddrNetlink{Family: unix.AF_NETLINK}); err != nil {
		q.Close()
		return nil, fmt.Errorf("bind NFQUEUE netlink socket: %w", err)
	}
	if err := q.configure(); err != nil {
		q.Close()
		return nil, fmt.Errorf("configure NFQUEUE %d: %w", number, err)
	}
	return q, nil
}

func fcqMessage(typ, flags uint16, seq uint32, number uint16) []byte {
	b := make([]byte, unix.NLMSG_HDRLEN+4, 64)
	binary.NativeEndian.PutUint16(b[4:], typ)
	binary.NativeEndian.PutUint16(b[6:], flags)
	binary.NativeEndian.PutUint32(b[8:], seq)
	// nfgen_family is AF_UNSPEC and version is NFNETLINK_V0.
	binary.BigEndian.PutUint16(b[unix.NLMSG_HDRLEN+2:], number)
	return b
}

func fcqAppendAttr(b []byte, typ uint16, data []byte) []byte {
	n := 4 + len(data)
	b = append(b, 0, 0, 0, 0)
	binary.NativeEndian.PutUint16(b[len(b)-4:], uint16(n))
	binary.NativeEndian.PutUint16(b[len(b)-2:], typ)
	b = append(b, data...)
	var padding [3]byte
	return append(b, padding[:(-n)&3]...)
}

func fcqConfigRequest(number uint16, seq uint32) []byte {
	return fcqConfigRequestRange(number, seq, fcqCopyLength)
}

func fcqConfigRequestRange(number uint16, seq, copyLen uint32) []byte {
	b := fcqMessage(fcqConfig, unix.NLM_F_REQUEST|unix.NLM_F_ACK, seq, number)
	b = fcqAppendAttr(b, fcqConfigCommand, []byte{fcqBind, 0, 0, 0})
	var params [5]byte
	binary.BigEndian.PutUint32(params[:], copyLen)
	params[4] = fcqCopyPacket
	return fcqFinish(fcqAppendAttr(b, fcqConfigParams, params[:]))
}

func fcqVerdictRequest(number uint16, id uint32, accept bool) []byte {
	action := uint32(fcqDrop)
	if accept {
		action = fcqAccept
	}
	return fcqVerdictPayloadRequest(number, id, action, nil)
}

func fcqVerdictPayloadRequest(number uint16, id, action uint32, payload []byte) []byte {
	b := fcqMessage(fcqVerdict, unix.NLM_F_REQUEST, 0, number)
	var verdict [8]byte
	binary.BigEndian.PutUint32(verdict[:4], action)
	binary.BigEndian.PutUint32(verdict[4:], id)
	b = fcqAppendAttr(b, fcqVerdictHeader, verdict[:])
	if len(payload) != 0 {
		b = fcqAppendAttr(b, fcqPayload, payload)
	}
	return fcqFinish(b)
}

func fcqFinish(b []byte) []byte {
	binary.NativeEndian.PutUint32(b, uint32(len(b)))
	return b
}

func (q *fullConeQueue) send(b []byte) error {
	for {
		err := unix.Sendto(q.fd, b, 0, &unix.SockaddrNetlink{Family: unix.AF_NETLINK})
		if err != unix.EINTR {
			return err
		}
	}
}

func (q *fullConeQueue) receive(buf []byte) (syscall.NetlinkMessage, error) {
	n, _, flags, from, err := unix.Recvmsg(q.fd, buf, nil, unix.MSG_DONTWAIT)
	if err != nil {
		return syscall.NetlinkMessage{}, err
	}
	kernel, ok := from.(*unix.SockaddrNetlink)
	if !ok || kernel.Pid != 0 || kernel.Groups != 0 {
		return syscall.NetlinkMessage{}, errors.New("NFQUEUE message is not from the kernel")
	}
	if flags&unix.MSG_TRUNC != 0 {
		return syscall.NetlinkMessage{}, errors.New("truncated NFQUEUE netlink datagram")
	}
	return fcqReadMessage(buf[:n])
}

func fcqReadMessage(b []byte) (syscall.NetlinkMessage, error) {
	var msg syscall.NetlinkMessage
	if len(b) < unix.NLMSG_HDRLEN {
		return msg, errors.New("short NFQUEUE netlink header")
	}
	n := int(binary.NativeEndian.Uint32(b))
	if n < unix.NLMSG_HDRLEN || n > len(b) || (len(b) != n && len(b) != (n+3)&^3) {
		return msg, errors.New("invalid NFQUEUE netlink message length")
	}
	// The kernel emits one packet (or one ACK) per datagram. Its final
	// zerocopy payload attribute may end without alignment padding.
	msg.Header.Type = binary.NativeEndian.Uint16(b[4:])
	msg.Header.Seq = binary.NativeEndian.Uint32(b[8:])
	msg.Data = b[unix.NLMSG_HDRLEN:n]
	return msg, nil
}

func fcqAck(data []byte) error {
	if len(data) < 4+unix.NLMSG_HDRLEN {
		return errors.New("short NFQUEUE netlink acknowledgment")
	}
	status := int32(binary.NativeEndian.Uint32(data))
	if status > 0 {
		return fmt.Errorf("invalid NFQUEUE netlink acknowledgment status %d", status)
	}
	if status < 0 {
		return syscall.Errno(-int64(status))
	}
	return nil
}

func (q *fullConeQueue) configure() error {
	const seq = 1
	if err := q.send(fcqConfigRequestRange(q.number, seq, q.copyLen)); err != nil {
		return err
	}
	deadline := time.Now().Add(3 * time.Second)
	poll := []unix.PollFd{{Fd: int32(q.fd), Events: unix.POLLIN}}
	var buf [4096]byte
	for {
		wait := time.Until(deadline)
		if wait <= 0 {
			return errors.New("timed out waiting for NFQUEUE setup acknowledgment")
		}
		n, err := unix.Poll(poll, int(wait/time.Millisecond)+1)
		if err == unix.EINTR || (err == nil && n == 0) {
			continue
		}
		if err != nil {
			return err
		}
		if poll[0].Revents&(unix.POLLHUP|unix.POLLNVAL) != 0 {
			return errors.New("NFQUEUE socket closed during setup")
		}
		msg, err := q.receive(buf[:])
		if err == unix.EINTR || err == unix.EAGAIN {
			continue
		}
		if err != nil {
			return err
		}
		if msg.Header.Type != unix.NLMSG_ERROR || msg.Header.Seq != seq {
			return errors.New("unexpected NFQUEUE message during bind")
		}
		return fcqAck(msg.Data)
	}
}

// Run handles cold, previously-unmapped IPv4 UDP source tuples. The caller
// installs the scoped nftables rule and synchronously publishes each mapping
// from the callback, before returning true to accept the queued packet.
// A callback must not call Close synchronously. Run reports any socket fault
// to the owner, which must tear down the queue rule before calling Close.
func (q *fullConeQueue) Run(allow func(netip.AddrPort) bool) error {
	if allow == nil {
		return errors.New("NFQUEUE requires a verdict callback")
	}
	return q.run(func(p fcqQueuedPacket) (uint32, []byte) {
		src := p.source()
		if src.IsValid() && allow(src) {
			return fcqAccept, nil
		}
		return fcqDrop, nil
	})
}

func (q *fullConeQueue) transientReadError(err error) bool {
	// A dropped kernel notification on a still-open queue is not a dead
	// worker. Keep the next cold mapping moving under ordinary pressure.
	return err == unix.EINTR || err == unix.EAGAIN || err == unix.ENOBUFS &&
		(q.copyLen == fcqCopyFull || q.resumeOnDrops)
}

func (q *fullConeQueue) run(verdict func(fcqQueuedPacket) (uint32, []byte)) error {
	q.mu.Lock()
	if q.closed {
		q.mu.Unlock()
		return nil
	}
	if q.done != nil {
		q.mu.Unlock()
		return errors.New("NFQUEUE receiver already started")
	}
	q.done = make(chan struct{})
	done := q.done
	q.mu.Unlock()
	defer close(done)

	poll := []unix.PollFd{{Fd: int32(q.fd), Events: unix.POLLIN}, {Fd: int32(q.wake), Events: unix.POLLIN}}
	bufferSize := 4096
	if q.copyLen == fcqCopyFull {
		bufferSize += fcqCopyFull
	}
	buf := make([]byte, bufferSize)
	for {
		_, err := unix.Poll(poll, -1)
		if err == unix.EINTR {
			continue
		}
		if err != nil {
			return fmt.Errorf("poll NFQUEUE %d: %w", q.number, err)
		}
		if poll[1].Revents != 0 {
			return nil
		}
		if poll[0].Revents&(unix.POLLHUP|unix.POLLNVAL) != 0 {
			return fmt.Errorf("NFQUEUE %d socket closed", q.number)
		}
		msg, err := q.receive(buf)
		if q.transientReadError(err) {
			continue
		}
		if err != nil {
			return fmt.Errorf("read NFQUEUE %d: %w", q.number, err)
		}
		switch msg.Header.Type {
		case fcqPacket:
			packet, err := fcqDecodePacket(msg.Data, q.number)
			if err != nil {
				return fmt.Errorf("decode NFQUEUE %d: %w", q.number, err)
			}
			action, payload := verdict(packet)
			if err := q.send(fcqVerdictPayloadRequest(q.number, packet.id, action, payload)); err != nil {
				return fmt.Errorf("send NFQUEUE %d verdict: %w", q.number, err)
			}
		case unix.NLMSG_ERROR:
			if err := fcqAck(msg.Data); err != nil {
				return fmt.Errorf("NFQUEUE %d verdict rejected: %w", q.number, err)
			}
		default:
			return fmt.Errorf("unexpected NFQUEUE %d netlink message type %d", q.number, msg.Header.Type)
		}
	}
}

// Close is idempotent and waits until the receiver no longer uses the fds.
// The Stop event interrupts its blocking poll without racing fd reuse.
func (q *fullConeQueue) Close() error {
	q.closeOnce.Do(func() {
		q.mu.Lock()
		q.closed = true
		done := q.done
		q.mu.Unlock()
		if done != nil {
			var event [8]byte
			binary.NativeEndian.PutUint64(event[:], 1)
			for {
				_, err := unix.Write(q.wake, event[:])
				if err != unix.EINTR {
					// EAGAIN already means there is a pending event.
					if err != unix.EAGAIN {
						q.closeErr = err
					}
					break
				}
			}
			<-done
		}
		q.closeErr = errors.Join(q.closeErr, unix.Close(q.fd), unix.Close(q.wake))
	})
	return q.closeErr
}

// Invalid UDP packets still return their known packet ID for an explicit
// NF_DROP. Corrupt message framing or an unknown ID stops the queue owner.
func fcqReadPacket(data []byte, number uint16) (uint32, netip.AddrPort, error) {
	p, err := fcqDecodePacket(data, number)
	return p.id, p.source(), err
}

type fcqQueuedPacket struct {
	id      uint32
	hook    byte
	size    uint32
	payload []byte
}

func (p fcqQueuedPacket) source() netip.AddrPort {
	return fcqUDPSource(p.payload, p.size)
}

func fcqDecodePacket(data []byte, number uint16) (fcqQueuedPacket, error) {
	var bad fcqQueuedPacket
	if len(data) < 4 || data[1] != 0 || binary.BigEndian.Uint16(data[2:]) != number {
		return bad, errors.New("invalid nfgenmsg")
	}
	family := data[0]
	var header, payload, caplen []byte
	for attrs := data[4:]; len(attrs) > 0; {
		if len(attrs) < 4 {
			return bad, errors.New("short NFQUEUE attribute header")
		}
		n := int(binary.NativeEndian.Uint16(attrs))
		step := (n + 3) &^ 3
		if n < 4 || n > len(attrs) || (step > len(attrs) && n != len(attrs)) {
			return bad, errors.New("invalid NFQUEUE attribute length")
		}
		if n == len(attrs) {
			step = n
		}
		value := attrs[4:n]
		switch binary.NativeEndian.Uint16(attrs[2:4]) & 0x3fff {
		case fcqPacketHeader:
			if header != nil || len(value) != 7 {
				return bad, errors.New("invalid NFQUEUE packet header")
			}
			header = value
		case fcqPayload:
			if payload != nil {
				return bad, errors.New("duplicate NFQUEUE payload")
			}
			payload = value
		case fcqCaptureLength:
			if caplen != nil || len(value) != 4 {
				return bad, errors.New("invalid NFQUEUE capture length")
			}
			caplen = value
		}
		attrs = attrs[step:]
	}
	if header == nil {
		return bad, errors.New("missing NFQUEUE packet ID")
	}
	packet := fcqQueuedPacket{id: binary.BigEndian.Uint32(header), hook: header[6]}
	if family != unix.AF_INET {
		return packet, nil
	}
	size := uint32(len(payload))
	if caplen != nil {
		size = binary.BigEndian.Uint32(caplen)
		if size < uint32(len(payload)) {
			return packet, nil
		}
	}
	packet.size, packet.payload = size, payload
	return packet, nil
}

func fcqUDPSource(p []byte, size uint32) netip.AddrPort {
	if len(p) < 28 || p[0]>>4 != 4 || p[9] != unix.IPPROTO_UDP {
		return netip.AddrPort{}
	}
	ihl := int(p[0]&15) * 4
	total := int(binary.BigEndian.Uint16(p[2:4]))
	frag := binary.BigEndian.Uint16(p[6:8])
	if ihl < 20 || len(p) < ihl+8 || total < ihl+8 || uint32(total) > size || frag&0xbfff != 0 {
		return netip.AddrPort{}
	}
	udp := p[ihl : ihl+8]
	src := binary.BigEndian.Uint16(udp)
	dst := binary.BigEndian.Uint16(udp[2:])
	n := int(binary.BigEndian.Uint16(udp[4:]))
	if src == 0 || dst == 0 || n < 8 || n > total-ihl {
		return netip.AddrPort{}
	}
	return netip.AddrPortFrom(netip.AddrFrom4([4]byte(p[12:16])), src)
}
