//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"errors"
	"fmt"
	"log"
	"os"
	"os/exec"
	"path/filepath"
	"strings"

	"github.com/lly8666/wobuzhidao/internal/v4productcli/rstguard"
)

func androidRSTCommand(ipv6 bool) rstguard.Runner {
	binary := "iptables"
	if ipv6 {
		binary = "ip6tables"
	}
	return func(args ...string) (string, error) {
		data, err := exec.Command(binary, args...).CombinedOutput()
		if err != nil {
			return "", fmt.Errorf("Android owned firewall operation: %w", err)
		}
		return string(data), nil
	}
}

func prepareAndroidCarrierRST(c config, port uint16) (func() error, error) {
	if os.Geteuid() != 0 {
		return nil, fmt.Errorf("Android carrier requires an already authorized root session")
	}
	dir := filepath.Dir(androidOwnedRouteJournal)
	if err := os.Mkdir(dir, 0700); err != nil && !errors.Is(err, os.ErrExist) {
		return nil, err
	}
	p := rstguard.Plan{Version: 2, Interface: c.rawInterface, SourceIP: c.localIP.String(),
		PeerIP: c.peerIP.String(), SourcePort: int(port), PeerPort: int(c.peerPort)}
	path := filepath.Join(dir, "rst-guard-"+p.ID()+".json")
	g, _, err := rstguard.New(androidRSTCommand(p.IsIPv6()), path, p)
	if err != nil {
		return nil, fmt.Errorf("Android owned carrier RST guard: %s: %w", rstguard.Class(err), err)
	}
	log.Printf("V4_PUBLIC_ANDROID_COLD_RST_GUARD_READY role=client family_ipv6=%t", p.IsIPv6())
	return g.Close, nil
}

func recoverAndroidCarrierRST() error {
	dir := filepath.Dir(androidOwnedRouteJournal)
	entries, err := os.ReadDir(dir)
	if errors.Is(err, os.ErrNotExist) {
		return nil
	}
	if err != nil {
		return err
	}
	scanned := 0
	var result error
	for _, entry := range entries {
		name := entry.Name()
		if name != "rst-guard.json" && !(strings.HasPrefix(name, "rst-guard-") && strings.HasSuffix(name, ".json")) {
			continue
		}
		scanned++
		if scanned > 32 {
			return errors.Join(result, fmt.Errorf("too many owned Android carrier journals"))
		}
		path := filepath.Join(dir, name)
		use6, e := rstguard.JournalIPv6(path)
		if e != nil {
			result = errors.Join(result, e)
			continue
		}
		_, e = rstguard.RecoverOwned(androidRSTCommand(use6), path)
		result = errors.Join(result, e)
	}
	if result == nil {
		log.Printf("V4_PUBLIC_ANDROID_RESTORE_RST_CLEARED role=client")
	}
	return result
}
