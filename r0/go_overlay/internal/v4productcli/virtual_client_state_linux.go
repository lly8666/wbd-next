//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
 "context"
 "os"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
 "github.com/lly8666/wobuzhidao/internal/realityfront"
)

// This private alternate path is populated only by the actual Android
// opt-in entry using the same-DSO registered TAP carrier. It is never parsed
// as a CLI option or selected by the existing Root/physical product.
type androidVirtualClientState struct {
 acquire func(context.Context,string,uint16,uint16,uint16)(*os.File,string,error)
 cleanup func()error
 startColdReader func(context.Context,*faketcp.ClientAssociation,faketcp.ClientFlow,chan<- error)(*realityfront.V4VirtualClientCarrier,error)
}
