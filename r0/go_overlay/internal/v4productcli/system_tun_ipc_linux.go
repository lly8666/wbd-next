//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"fmt"
	"net"
	"os"
	"syscall"
)

// receiveSystemTunFD accepts one borrowed-descriptor message over an already
// connected, private, one-shot channel. The caller owns the connection and
// derives expectedUID from its authenticated session, not from the message.
func receiveSystemTunFD(conn *net.UnixConn, expectedUID uint32) (*os.File, error) {
	if err := confirmSystemTunPeer(conn, expectedUID); err != nil {
		return nil, err
	}
	raw, err := conn.SyscallConn()
	if err != nil {
		return nil, err
	}
	var payload [2]byte
	control := make([]byte, syscall.CmsgSpace(4*4))
	var n, oobn, flags int
	var recvErr error
	err = raw.Read(func(fd uintptr) bool {
		n, oobn, flags, _, recvErr = syscall.Recvmsg(int(fd), payload[:], control, syscall.MSG_CMSG_CLOEXEC)
		return recvErr != syscall.EAGAIN && recvErr != syscall.EWOULDBLOCK
	})
	if err != nil {
		return nil, err
	}
	if recvErr != nil {
		return nil, recvErr
	}
	messages, parseErr := syscall.ParseSocketControlMessage(control[:oobn])
	var rights []int
	valid := parseErr == nil
	for _, message := range messages {
		fds, err := syscall.ParseUnixRights(&message)
		if err != nil {
			valid = false
		}
		rights = append(rights, fds...)
	}
	if !valid || flags&(syscall.MSG_TRUNC|syscall.MSG_CTRUNC) != 0 ||
		n != 1 || payload[0] != 'T' || len(messages) != 1 || len(rights) != 1 {
		for _, fd := range rights {
			_ = syscall.Close(fd)
		}
		return nil, fmt.Errorf("system TUN handoff requires exactly one descriptor")
	}
	return os.NewFile(uintptr(rights[0]), "system-tun-handoff"), nil
}

func confirmSystemTunPeer(conn *net.UnixConn, expectedUID uint32) error {
	raw, err := conn.SyscallConn()
	if err != nil {
		return err
	}
	var credentials *syscall.Ucred
	var credentialErr error
	if err := raw.Control(func(fd uintptr) {
		credentials, credentialErr = syscall.GetsockoptUcred(int(fd), syscall.SOL_SOCKET, syscall.SO_PEERCRED)
	}); err != nil {
		return err
	}
	if credentialErr != nil {
		return credentialErr
	}
	if credentials.Uid != expectedUID {
		return fmt.Errorf("unexpected system TUN sender")
	}
	return nil
}
