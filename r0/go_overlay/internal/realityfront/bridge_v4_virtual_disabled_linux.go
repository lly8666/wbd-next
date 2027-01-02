//go:build linux && cgo && wbd_v4_embedded_go && (!android || !wbd_virtual_lan_m4_experiment)

package realityfront

import (
 "context"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
)

// No capability or alternate startup in ordinary/default builds.
// The Android opt-in implementation must own the real same-DSO cold endpoint.
type V4VirtualClientCarrier struct{}
func(*V4VirtualClientCarrier)valid()bool{return false}
func(*V4VirtualClientCarrier)quiesce(context.Context)error{return ErrAdmissionUnsupported}
func(*V4VirtualClientCarrier)attach(uint64,faketcp.ClientFlow,faketcp.ClientHandoff)error{return ErrAdmissionUnsupported}
func(*V4VirtualClientCarrier)start(uint64)error{return ErrAdmissionUnsupported}
func(*V4VirtualClientCarrier)stopLate()error{return ErrAdmissionUnsupported}
func(*V4VirtualClientCarrier)StartLateGuard(context.Context,*faketcp.ClientAssociation)error{return ErrAdmissionUnsupported}
