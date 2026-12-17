//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"encoding/binary"
	"fmt"
	"time"

	"golang.org/x/sys/unix"
)

// Linux UAPI linux/{netlink,netfilter/nfnetlink}.h. The message header
// is native endian; nfgenmsg.res_id is network endian.
const (
	fcNFTSubsystem  = 10
	fcNFTBatchBegin = unix.NLMSG_MIN_TYPE
	fcNFTBatchEnd   = unix.NLMSG_MIN_TYPE + 1
	fcNFTHeaderSize = unix.NLMSG_HDRLEN + 4
	fcNFTMaxBatch   = 128 << 10
	fcNFTMaxOps     = 256
	fcNFTMaxReply   = 4 << 20
	fcNFTMaxRows    = 8192
	fcNFTIOTimeout  = 3 * time.Second
)

type fcNFTMessage struct {
	cmd   uint8 // NFT_MSG_* (without the subsystem)
	flags uint16
	attrs []byte // without nfgenmsg
}

// Only a verified negative response to this request is a kernel rejection.
// A failed send or an incomplete ACK stream may have an indeterminate result.
type fcNFTRejected struct {
	errno unix.Errno
	typ   uint16
	seq   uint32
}

func (e *fcNFTRejected) Error() string {
	return fmt.Sprintf("nf_tables rejected message %#x seq=%d: %s", e.typ, e.seq, e.errno)
}

func (e *fcNFTRejected) Unwrap() error { return e.errno }

// Socket creation did not send anything. Keep this distinct from a rejected
// transaction and from an operation whose result cannot be established.
type fcNFTUnavailable struct{ err error }

func (e *fcNFTUnavailable) Error() string {
	return fmt.Sprintf("open nf_tables netlink socket: %v", e.err)
}
func (e *fcNFTUnavailable) Unwrap() error { return e.err }

func fcNFTType(cmd uint8) uint16 { return fcNFTSubsystem<<8 | uint16(cmd) }

func fcNFTAppendMessage(b []byte, typ, flags uint16, seq uint32, family uint8, resource uint16, attrs []byte) []byte {
	start := len(b)
	n := fcNFTHeaderSize + len(attrs)
	b = append(b, make([]byte, (n+3)&^3)...)
	frame := b[start:]
	binary.NativeEndian.PutUint32(frame, uint32(n))
	binary.NativeEndian.PutUint16(frame[4:], typ)
	binary.NativeEndian.PutUint16(frame[6:], flags)
	binary.NativeEndian.PutUint32(frame[8:], seq)
	frame[unix.NLMSG_HDRLEN] = family
	binary.BigEndian.PutUint16(frame[unix.NLMSG_HDRLEN+2:], resource)
	copy(frame[fcNFTHeaderSize:], attrs)
	return b
}

func fcNFTBatchWire(messages []fcNFTMessage) ([]byte, []uint16, error) {
	if len(messages) == 0 || len(messages) > fcNFTMaxOps {
		return nil, nil, fmt.Errorf("nf_tables batch operation count %d out of range", len(messages))
	}
	total := 2 * fcNFTHeaderSize
	for _, m := range messages {
		if len(m.attrs) > fcNFTMaxBatch {
			return nil, nil, fmt.Errorf("nf_tables batch exceeds %d bytes", fcNFTMaxBatch)
		}
		total += (fcNFTHeaderSize + len(m.attrs) + 3) &^ 3
		if total > fcNFTMaxBatch {
			return nil, nil, fmt.Errorf("nf_tables batch exceeds %d bytes", fcNFTMaxBatch)
		}
	}
	b := make([]byte, 0, total)
	req := make([]uint16, 0, len(messages)+2)
	appendOp := func(typ, flags uint16, family uint8, resource uint16, attrs []byte) {
		req = append(req, typ)
		b = fcNFTAppendMessage(b, typ, flags, uint32(len(req)), family, resource, attrs)
	}
	appendOp(fcNFTBatchBegin, unix.NLM_F_REQUEST, unix.AF_UNSPEC, fcNFTSubsystem, nil)
	for _, m := range messages {
		appendOp(fcNFTType(m.cmd), m.flags|unix.NLM_F_REQUEST|unix.NLM_F_ACK, unix.AF_INET, 0, m.attrs)
	}
	appendOp(fcNFTBatchEnd, unix.NLM_F_REQUEST, unix.AF_UNSPEC, fcNFTSubsystem, nil)
	return b, req, nil
}

func fcNFTOpen() (int, error) {
	fd, err := unix.Socket(unix.AF_NETLINK, unix.SOCK_DGRAM|unix.SOCK_CLOEXEC|unix.SOCK_NONBLOCK, unix.NETLINK_NETFILTER)
	if err != nil {
		return -1, &fcNFTUnavailable{err}
	}
	if err = unix.Bind(fd, &unix.SockaddrNetlink{Family: unix.AF_NETLINK}); err == nil {
		// Up to fcNFTMaxOps acknowledgements may be queued before the first
		// receive. Request bounded receive space; the OS may further clamp it.
		err = unix.SetsockoptInt(fd, unix.SOL_SOCKET, unix.SO_RCVBUF, 512<<10)
	}
	if err != nil {
		unix.Close(fd)
		return -1, fmt.Errorf("prepare nf_tables netlink socket: %w", err)
	}
	// Optional on older kernels. We validate the embedded nlmsghdr, even
	// when the kernel omits the rest of the original request.
	_ = unix.SetsockoptInt(fd, unix.SOL_NETLINK, unix.NETLINK_CAP_ACK, 1)
	return fd, nil
}

func fcNFTPoll(fd int, events int16, deadline time.Time) error {
	for {
		left := time.Until(deadline)
		if left <= 0 {
			return unix.ETIMEDOUT
		}
		fds := [1]unix.PollFd{{Fd: int32(fd), Events: events}}
		n, err := unix.Poll(fds[:], int((left+time.Millisecond-1)/time.Millisecond))
		switch {
		case err == unix.EINTR:
			continue
		case err != nil:
			return err
		case n == 0:
			return unix.ETIMEDOUT
		case fds[0].Revents&(unix.POLLNVAL|unix.POLLHUP) != 0:
			return unix.EIO
		default: // Also let send/recv report errors signalled by POLLERR.
			return nil
		}
	}
}

func fcNFTSend(fd int, data []byte, deadline time.Time) error {
	to := unix.SockaddrNetlink{Family: unix.AF_NETLINK}
	for time.Now().Before(deadline) {
		err := unix.Sendto(fd, data, 0, &to)
		switch err {
		case unix.EINTR:
			continue
		case unix.EAGAIN:
			if err = fcNFTPoll(fd, unix.POLLOUT, deadline); err != nil {
				return err
			}
		default:
			return err
		}
	}
	return unix.ETIMEDOUT
}

func fcNFTReceive(fd int, buf []byte, deadline time.Time) ([]byte, error) {
	for time.Now().Before(deadline) {
		n, _, flags, from, err := unix.Recvmsg(fd, buf, nil, 0)
		switch err {
		case unix.EINTR:
			continue
		case unix.EAGAIN:
			if err = fcNFTPoll(fd, unix.POLLIN, deadline); err != nil {
				return nil, err
			}
			continue
		case nil:
		default:
			return nil, err
		}
		kernel, ok := from.(*unix.SockaddrNetlink)
		if !ok || kernel.Pid != 0 || kernel.Groups != 0 || flags&unix.MSG_TRUNC != 0 || n == 0 {
			return nil, fmt.Errorf("invalid, truncated, or non-kernel nf_tables response")
		}
		return buf[:n], nil
	}
	return nil, unix.ETIMEDOUT
}

type fcNFTFrame struct {
	typ, flags uint16
	seq        uint32
	payload    []byte
}

func fcNFTWalk(b []byte, visit func(fcNFTFrame) error) error {
	for len(b) != 0 {
		if len(b) < unix.NLMSG_HDRLEN {
			return fmt.Errorf("truncated Netlink header")
		}
		n := uint64(binary.NativeEndian.Uint32(b))
		if n < unix.NLMSG_HDRLEN || n > uint64(len(b)) {
			return fmt.Errorf("invalid Netlink message length %d", n)
		}
		step := (n + 3) &^ 3
		if step > uint64(len(b)) {
			// Some senders omit padding on the very last message.
			if n != uint64(len(b)) {
				return fmt.Errorf("truncated Netlink alignment")
			}
			step = n
		}
		frame := fcNFTFrame{
			typ:     binary.NativeEndian.Uint16(b[4:]),
			flags:   binary.NativeEndian.Uint16(b[6:]),
			seq:     binary.NativeEndian.Uint32(b[8:]),
			payload: b[unix.NLMSG_HDRLEN:n],
		}
		if err := visit(frame); err != nil {
			return err
		}
		b = b[step:]
	}
	return nil
}

func fcNFTStatus(payload []byte) (unix.Errno, error) {
	if len(payload) < 4 {
		return 0, fmt.Errorf("truncated Netlink status")
	}
	s := int32(binary.NativeEndian.Uint32(payload))
	if s > 0 || s < -4095 {
		return 0, fmt.Errorf("invalid Netlink status %d", s)
	}
	return unix.Errno(-s), nil
}

func fcNFTAcknowledge(f fcNFTFrame, requestType uint16) error {
	// nlmsgerr includes the status and the header of the original request.
	if len(f.payload) < 4+unix.NLMSG_HDRLEN ||
		binary.NativeEndian.Uint16(f.payload[8:]) != requestType ||
		binary.NativeEndian.Uint32(f.payload[12:]) != f.seq {
		return fmt.Errorf("Netlink ACK does not match request %#x seq=%d", requestType, f.seq)
	}
	status, err := fcNFTStatus(f.payload)
	if err != nil {
		return err
	}
	if status != 0 {
		return &fcNFTRejected{status, requestType, f.seq}
	}
	return nil
}

func fcNFTBatchAcks(req []uint16, receive func() ([]byte, error)) error {
	seen := make([]bool, len(req))
	todo := len(req) - 2
	for todo != 0 {
		b, err := receive()
		if err != nil {
			return err
		}
		err = fcNFTWalk(b, func(f fcNFTFrame) error {
			if f.typ == unix.NLMSG_OVERRUN {
				return unix.ENOBUFS
			}
			if f.seq == 0 || f.seq > uint32(len(req)) || f.typ != unix.NLMSG_ERROR {
				return fmt.Errorf("unexpected nf_tables batch reply type=%#x seq=%d", f.typ, f.seq)
			}
			i := int(f.seq - 1)
			if err := fcNFTAcknowledge(f, req[i]); err != nil {
				return err
			}
			// Successful delimiters are not portable; errors on either
			// delimiter still reject the entire batch.
			if i > 0 && i < len(req)-1 && !seen[i] {
				seen[i] = true
				todo--
			}
			return nil
		})
		if err != nil {
			return err
		}
	}
	return nil
}

func fcNFTNoSocketError(fd int) error {
	status, err := unix.GetsockoptInt(fd, unix.SOL_SOCKET, unix.SO_ERROR)
	if err != nil {
		return err
	}
	if status != 0 {
		return unix.Errno(status)
	}
	return nil
}

func fcNFTBatch(messages []fcNFTMessage) error {
	b, req, err := fcNFTBatchWire(messages)
	if err != nil {
		return err
	}
	fd, err := fcNFTOpen()
	if err != nil {
		return err
	}
	defer unix.Close(fd)
	deadline := time.Now().Add(fcNFTIOTimeout)
	// One datagram is one atomic transaction; never retry a sent batch.
	if err := fcNFTSend(fd, b, deadline); err != nil {
		return fmt.Errorf("send nf_tables batch, outcome indeterminate: %w", err)
	}
	buf := make([]byte, fcNFTMaxBatch)
	err = fcNFTBatchAcks(req, func() ([]byte, error) { return fcNFTReceive(fd, buf, deadline) })
	if err == nil {
		err = fcNFTNoSocketError(fd) // In particular, don't hide pending ENOBUFS.
	}
	if _, rejected := err.(*fcNFTRejected); err != nil && !rejected {
		err = fmt.Errorf("nf_tables batch acknowledgement incomplete, outcome indeterminate: %w", err)
	}
	return err
}

func fcNFTReadQuery(typ uint16, dump bool, receive func() ([]byte, error)) ([][]byte, error) {
	var result [][]byte
	var bytes int
	acked, multipart, done := false, dump, false
	for !done && !(acked && !multipart && len(result) != 0) {
		b, err := receive()
		if err != nil {
			return nil, err
		}
		err = fcNFTWalk(b, func(f fcNFTFrame) error {
			if f.typ == unix.NLMSG_OVERRUN {
				return unix.ENOBUFS
			}
			if f.seq != 1 || done {
				return fmt.Errorf("unexpected nf_tables query reply type=%#x seq=%d", f.typ, f.seq)
			}
			if f.flags&unix.NLM_F_DUMP_INTR != 0 {
				return fmt.Errorf("nf_tables dump interrupted: %w", unix.EINTR)
			}
			if f.flags&unix.NLM_F_MULTI != 0 {
				multipart = true
			}
			switch f.typ {
			case unix.NLMSG_ERROR:
				if err := fcNFTAcknowledge(f, typ); err != nil {
					return err
				}
				acked = true
			case unix.NLMSG_DONE:
				if !multipart {
					return fmt.Errorf("unexpected non-multipart nf_tables query completion")
				}
				if len(f.payload) != 0 {
					status, err := fcNFTStatus(f.payload)
					if err != nil {
						return err
					}
					if status == unix.EINTR {
						return fmt.Errorf("nf_tables dump interrupted: %w", status)
					}
					if status != 0 {
						return &fcNFTRejected{status, typ, f.seq}
					}
				}
				done = true
			default:
				// GET replies generally have a NEW opcode; the caller
				// supplies the request and interprets returned attributes.
				if f.typ>>8 != fcNFTSubsystem || len(f.payload) < 4 || f.payload[1] != 0 {
					return fmt.Errorf("invalid nf_tables query response type=%#x", f.typ)
				}
				attrs := f.payload[4:]
				bytes += len(attrs)
				if bytes > fcNFTMaxReply || len(result) >= fcNFTMaxRows {
					return fmt.Errorf("nf_tables query response exceeds bounded size")
				}
				result = append(result, append([]byte(nil), attrs...))
			}
			return nil
		})
		if err != nil {
			return nil, err
		}
	}
	return result, nil
}

func fcNFTQuery(message fcNFTMessage) ([][]byte, error) {
	if len(message.attrs) > fcNFTMaxBatch-fcNFTHeaderSize {
		return nil, fmt.Errorf("nf_tables query request exceeds %d bytes", fcNFTMaxBatch)
	}
	fd, err := fcNFTOpen()
	if err != nil {
		return nil, err
	}
	defer unix.Close(fd)
	deadline := time.Now().Add(fcNFTIOTimeout)
	typ := fcNFTType(message.cmd)
	dump := message.flags&unix.NLM_F_DUMP == unix.NLM_F_DUMP
	flags := message.flags | unix.NLM_F_REQUEST
	if !dump {
		flags |= unix.NLM_F_ACK
	}
	b := fcNFTAppendMessage(nil, typ, flags, 1, unix.AF_INET, 0, message.attrs)
	if err := fcNFTSend(fd, b, deadline); err != nil {
		return nil, fmt.Errorf("send nf_tables query: %w", err)
	}
	buf := make([]byte, fcNFTMaxBatch)
	result, err := fcNFTReadQuery(typ, dump, func() ([]byte, error) { return fcNFTReceive(fd, buf, deadline) })
	if err == nil {
		err = fcNFTNoSocketError(fd)
	}
	if err != nil {
		return nil, fmt.Errorf("receive nf_tables query: %w", err)
	}
	return result, nil
}
