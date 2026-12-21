//go:build windows

package windowsclient

import (
	"fmt"
	"syscall"
	"unsafe"

	"golang.org/x/sys/windows"
)

var (
	winUplinkGUIDToLUID = n4Iphlpapi.NewProc("ConvertInterfaceGuidToLuid")
	winUplinkLUIDToIndex = n4Iphlpapi.NewProc("ConvertInterfaceLuidToIndex")
)

func windowsUplinkGUID(s string) (windows.GUID, error) {
	if len(s) == 36 {
		s = "{" + s + "}"
	}
	guid, err := windows.GUIDFromString(s)
	if err != nil || guid == (windows.GUID{}) {
		return windows.GUID{}, fmt.Errorf("uplink-guid must be a Windows network interface GUID")
	}
	return guid, nil
}

// ValidateWindowsUplinkGUID checks configuration syntax only.
func ValidateWindowsUplinkGUID(s string) error {
	if s == "" {
		return nil
	}
	_, err := windowsUplinkGUID(s)
	return err
}

// WindowsUplinkIndex resolves the saved stable identity for this lookup.
// Empty retains the original automatic selection. An unavailable explicit
// NIC never returns a usable zero index.
func WindowsUplinkIndex(s string) (uint32, error) {
	if s == "" {
		return 0, nil
	}
	guid, err := windowsUplinkGUID(s)
	if err != nil {
		return 0, err
	}
	var luid uint64
	r, _, _ := winUplinkGUIDToLUID.Call(uintptr(unsafe.Pointer(&guid)), uintptr(unsafe.Pointer(&luid)))
	if r != 0 {
		return 0, fmt.Errorf("selected Windows uplink is unavailable; select it again or use Windows automatic: %w", syscall.Errno(r))
	}
	var idx uint32
	r, _, _ = winUplinkLUIDToIndex.Call(uintptr(unsafe.Pointer(&luid)), uintptr(unsafe.Pointer(&idx)))
	if r != 0 || idx == 0 {
		return 0, fmt.Errorf("selected Windows uplink has no active interface index (status %d)", r)
	}
	return idx, nil
}

func scopeWindowsIPv4Adapters(adapters map[uint32]nativeAdapterInfo, required uint32) map[uint32]nativeAdapterInfo {
	if required == 0 {
		return adapters
	}
	if a, ok := adapters[required]; ok {
		return map[uint32]nativeAdapterInfo{required: a}
	}
	return nil
}
