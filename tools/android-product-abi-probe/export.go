//go:build android && cgo && wbd_v4_embedded_go

package main

/*
#include <stdlib.h>
*/
import "C"
import (
    "fmt"
    "os"
    "reflect"
    "runtime"

    "github.com/lly8666/wobuzhidao/internal/v4productcli"
)

// WBDProductABIBuild identifies the original compiled production entry by PC.
// No CLI or transport function is called.
//export WBDProductABIBuild
func WBDProductABIBuild() *C.char {
    entry := runtime.FuncForPC(reflect.ValueOf(v4productcli.RunAndroidRootClient).Pointer())
    provider := runtime.FuncForPC(reflect.ValueOf(v4productcli.NewAndroidInnerTunProvider).Pointer())
    jni := runtime.FuncForPC(reflect.ValueOf(v4productcli.NewAndroidInnerTunJNI).Pointer())
    acquire := runtime.FuncForPC(reflect.ValueOf((*v4productcli.AndroidInnerTunProvider).AcquireAuthenticatedTun).Pointer())
    closeOwner := runtime.FuncForPC(reflect.ValueOf((*v4productcli.AndroidInnerTunProvider).Close).Pointer())
    if entry == nil || provider == nil || jni == nil || acquire == nil || closeOwner == nil {
        return nil
    }
    return C.CString(fmt.Sprintf("uid=%d go=%s entry=%s", os.Getuid(), runtime.Version(), entry.Name()))
}
