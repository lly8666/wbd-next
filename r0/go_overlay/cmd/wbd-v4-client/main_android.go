//go:build android && cgo && wbd_v4_embedded_go

package main

import (
	"github.com/lly8666/wobuzhidao/internal/v4productcli"
	"log"
	"os"
)

func main() {
	if e := v4productcli.RunAndroidRootClient(os.Args[1:]); e != nil {
		log.Fatal(e)
	}
}
