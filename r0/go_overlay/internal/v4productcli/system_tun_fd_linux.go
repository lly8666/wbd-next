//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"encoding/binary"
	"fmt"
	"os"
	"syscall"
	"unsafe"
)

const systemTunGetIFF = 0x800454d2

// duplicateSystemTun retains a separate reference to a TUN already created
// by an authorized owner. The source remains owned by the caller.
func duplicateSystemTun(source *os.File, expected string) (*os.File, error) {
	return duplicateSystemTunWith(source, expected, systemTunName)
}

func duplicateSystemTunWith(source *os.File, expected string, inspect func(*os.File) (string, error)) (*os.File, error) {
	if source == nil || len(expected) == 0 || len(expected) >= 16 {
		return nil, fmt.Errorf("system TUN requires a source and interface name")
	}
	raw, err := source.SyscallConn()
	if err != nil {
		return nil, err
	}
	var fd uintptr
	var errno syscall.Errno
	err = raw.Control(func(sourceFD uintptr) {
		fd, _, errno = syscall.Syscall(syscall.SYS_FCNTL, sourceFD, syscall.F_DUPFD_CLOEXEC, 0)
	})
	if err != nil {
		return nil, err
	}
	if errno != 0 {
		return nil, errno
	}
	clone := os.NewFile(fd, expected)
	name, err := inspect(clone)
	if err != nil {
		_ = clone.Close()
		return nil, err
	}
	if name != expected {
		_ = clone.Close()
		return nil, fmt.Errorf("system TUN interface does not match")
	}
	return clone, nil
}

func systemTunName(f *os.File) (string, error) {
	var ifr [40]byte
	_, _, errno := syscall.Syscall(syscall.SYS_IOCTL, f.Fd(), systemTunGetIFF, uintptr(unsafe.Pointer(&ifr[0])))
	if errno != 0 {
		return "", errno
	}
	const tunNoPI, tunWithMetadata = 0x1001, 0x4002
	flags := binary.NativeEndian.Uint16(ifr[16:18])
	if flags&tunNoPI != tunNoPI || flags&tunWithMetadata != 0 {
		return "", fmt.Errorf("system TUN frame format does not match the inner data path")
	}
	n := 0
	for n < 16 && ifr[n] != 0 {
		n++
	}
	return string(ifr[:n]), nil
}
