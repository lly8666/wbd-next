//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"context"
	"crypto/rand"
	"encoding/binary"
	"errors"
	"log"
	"os/exec"
	"regexp"
	"strconv"
	"strings"
	"time"

	"github.com/lly8666/wobuzhidao/internal/v4productcli/dnsnative"
	"github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
	"golang.org/x/sys/unix"
)

func androidMarkDNSUpstream(fd int) error {
	m, e := unix.GetsockoptInt(fd, unix.SOL_SOCKET, unix.SO_MARK)
	if e != nil {
		return e
	}
	return unix.SetsockoptInt(fd, unix.SOL_SOCKET, unix.SO_MARK, m|rootjournal.SystemDNSUpstreamMark)
}

// IDnsResolver's stable AIDL flushNetworkCache(NetId) transaction is #11.
// The platform checks NETWORK_STACK; this does not change resolver settings
// or request a permission bypass. The result is only a success if the
// service identifies itself and returns a zero-exception parcel.
var androidDNSCacheOK = regexp.MustCompile(`^Result: Parcel\([ \t]*00000000[ \t]+'\.\.\.\.'\)$`)

func androidFlushSystemDNS(ctx context.Context, netID uint16) bool {
	descriptor, e := exec.CommandContext(ctx, "service", "check", "dnsresolver").Output()
	if e != nil || strings.TrimSpace(string(descriptor)) != "Service dnsresolver: found" {
		return false
	}
	ids := map[uint16]bool{netID: true}
	dump, e := exec.CommandContext(ctx, "dumpsys", "-t", "2", "dnsresolver").Output()
	selectedListed := false
	if e == nil {
		for _, line := range strings.Split(string(dump), "\n") {
			label, n, ok := strings.Cut(strings.TrimSpace(line), ": ")
			if !ok || label != "NetId" {
				continue
			}
			id, e := strconv.ParseUint(n, 10, 16)
			if e == nil && id != 0 {
				selectedListed = selectedListed || uint16(id) == netID
				ids[uint16(id)] = true
			}
			if len(ids) >= 64 {
				break
			}
		}
	}
	// The selected physical network must be checked even if dumpsys is
	// restricted. Other currently live, reported NetIDs share this scope.
	flush := func(id uint16) bool {
		reply, e := exec.CommandContext(ctx, "service", "call", "dnsresolver", "11", "i32", strconv.Itoa(int(id))).Output()
		return e == nil && androidDNSCacheOK.MatchString(strings.TrimSpace(string(reply)))
	}
	if !flush(netID) {
		return false
	}
	delete(ids, netID)
	ok := e == nil && selectedListed
	for id := range ids {
		ok = flush(id) && ok
	}
	return ok
}

func startAndroidSystemDNS(plan rootjournal.SystemDNSPlan, netID uint16, generation uint64, resolver *dnsnative.Resolver) (func() error, error) {
	ctx := context.Background()
    var v4,v6 *dnsnative.Relay
    var e error
    for attempt:=0;attempt<8;attempt++ {
        var seed [2]byte
        if _,e=rand.Read(seed[:]);e!=nil{return nil,e}
        plan.RelayPort=49152+binary.BigEndian.Uint16(seed[:])%16384
        v4,e=dnsnative.StartSystem(ctx,generation,resolver,false,0,"lo",plan.RelayPort)
        if e==nil {
            v6,e=dnsnative.StartSystem(ctx,generation,resolver,true,rootjournal.SystemDNSReplyMark,"lo",plan.RelayPort)
            if e==nil{break}
            e=errors.Join(e,v4.Close())
        }
        if !errors.Is(e,unix.EADDRINUSE) {break}
    }
    if e!=nil {
        log.Print("V4_PUBLIC_ANDROID_SYSTEM_DNS_PRIVATE_BIND_FAILED")
        return nil,e
    }
	plan.ScopedTetherInput = true
	owner, e := rootjournal.StartSystemDNS(androidOwnedIP, androidOwnedDNSFirewall, androidOwnedRouteJournal,
		plan)
	if e != nil {
        log.Print("V4_PUBLIC_ANDROID_SYSTEM_DNS_KERNEL_HOOK_FAILED")
		return nil, errors.Join(e, v6.Close(), v4.Close())
	}
	cacheContext, cancel := context.WithTimeout(ctx, 4*time.Second)
	if androidFlushSystemDNS(cacheContext, netID) {
		log.Print("V4_PUBLIC_ANDROID_SYSTEM_DNS_CACHE_FLUSHED")
	} else {
		log.Print("V4_PUBLIC_ANDROID_SYSTEM_DNS_CACHE_UNVERIFIED")
	}
	cancel()
	log.Print("V4_PUBLIC_ANDROID_SYSTEM_DNS_READY")
	log.Print("V4_PUBLIC_ANDROID_TETHER_DNS_PORT_QUALIFIED")
	log.Print("V4_PUBLIC_ANDROID_DNS6_READY")
	return func() error {
		if e := owner.Stop(); e != nil {
			return e
		}
		ctx, cancel := context.WithTimeout(context.Background(), 4*time.Second)
		defer cancel()
		// Clear split/tunnel answers before the next physical bootstrap.
		e := errors.Join(v6.Close(), v4.Close())
		if androidFlushSystemDNS(ctx, netID) {
			log.Print("V4_PUBLIC_ANDROID_SYSTEM_DNS_CACHE_RESTORED")
		}
		return e
	}, nil
}
