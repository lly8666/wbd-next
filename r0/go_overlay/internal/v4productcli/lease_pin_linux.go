package v4productcli

import (
	"encoding/binary"
	"encoding/hex"
	"fmt"
	"net/netip"
	"strings"
	"sync/atomic"
)

// Only authenticated IPv4 configuration with successful kernel readback pins
// an owned TUN lease. A local placeholder and failed connection attempts do not.
type ownedIPv4LeaseState struct {
	verified atomic.Bool
}

func (s *ownedIPv4LeaseState) markVerified() { s.verified.Store(true) }

func (s *ownedIPv4LeaseState) keepForGeneration(game, overlap bool) bool {
	return overlap || (game && s.verified.Load())
}

type automaticClientReservationConfig struct {
	Username       string `json:"username"`
	InstallationID string `json:"installation-id"`
	Lease4         string `json:"lease4"`
}

type automaticClientKey struct {
	username     string
	installation [16]byte
}

// An optional, server-owned address for an already authenticated installation.
// No client request supplies an address. Unlisted installations use the old pool.
type automaticClientReservations map[automaticClientKey]netip.Prefix

func checkAutomaticClientReservations(entries []automaticClientReservationConfig, users map[string]string, legacyManual map[string]string, tun, pool netip.Prefix) (automaticClientReservations, error) {
	if len(entries) == 0 || len(entries) > 4096 || !tun.IsValid() || !tun.Addr().Is4() ||
		tun.Bits() > 30 || !pool.IsValid() || !pool.Addr().Is4() {
		return nil, fmt.Errorf("auto-client-reservations requires a server TUN and an automatic IPv4 pool")
	}
	r := make(automaticClientReservations, len(entries))
	used := make(map[netip.Addr]struct{}, len(entries)+len(legacyManual))
	for _, value := range legacyManual {
		p, err := netip.ParsePrefix(value)
		if err != nil {
			return nil, fmt.Errorf("invalid existing manual client lease")
		}
		used[p.Addr()] = struct{}{}
	}
	network := tun.Masked().Addr().As4()
	last := binary.BigEndian.Uint32(network[:]) | uint32((uint64(1)<<uint(32-tun.Bits()))-1)
	for i, entry := range entries {
		if _, ok := users[entry.Username]; !ok {
			return nil, fmt.Errorf("auto-client-reservations entry %d: account is not in the server roster", i+1)
		}
		var key automaticClientKey
		key.username = entry.Username
		id, err := hex.DecodeString(entry.InstallationID)
		if err != nil || len(id) != len(key.installation) {
			return nil, fmt.Errorf("auto-client-reservations entry %d: installation-id must be 32 hex digits", i+1)
		}
		copy(key.installation[:], id)
		if key.installation == [16]byte{} {
			return nil, fmt.Errorf("auto-client-reservations entry %d: installation-id must not be zero", i+1)
		}
		if _, ok := r[key]; ok {
			return nil, fmt.Errorf("auto-client-reservations entry %d: duplicate account and installation", i+1)
		}
		p, err := netip.ParsePrefix(entry.Lease4)
		if err != nil || !p.Addr().Is4() || !p.Addr().IsPrivate() || p.Bits() != 32 ||
			!tun.Contains(p.Addr()) || p.Addr() == tun.Addr() || p.Addr() == tun.Masked().Addr() || pool.Contains(p.Addr()) {
			return nil, fmt.Errorf("auto-client-reservations entry %d: use a private host /32 inside the TUN and outside the automatic pool", i+1)
		}
		addr := p.Addr().As4()
		if binary.BigEndian.Uint32(addr[:]) == last {
			return nil, fmt.Errorf("auto-client-reservations entry %d: the TUN broadcast is not a client address", i+1)
		}
		if _, ok := used[p.Addr()]; ok {
			return nil, fmt.Errorf("auto-client-reservations entry %d: IPv4 address is already reserved", i+1)
		}
		used[p.Addr()] = struct{}{}
		r[key] = p
	}
	return r, nil
}

// The caller must still apply the existing protected automatic identity check
// before granting the returned address.
func (r automaticClientReservations) lookup(username string, installation []byte) (netip.Prefix, bool) {
	if len(r) == 0 || len(installation) != 16 {
		return netip.Prefix{}, false
	}
	key := automaticClientKey{username: username, installation: [16]byte(installation)}
	p, ok := r[key]
	return p, ok
}

// The setting is an expectation, not an address sent to the allocator.
func parseExpectedClientLease4(raw string) (netip.Addr, error) {
	raw = strings.TrimSpace(raw)
	if raw == "" {
		return netip.Addr{}, nil
	}
	address, err := netip.ParseAddr(strings.TrimSuffix(raw, "/32"))
	if err != nil || !address.Is4() || !address.IsPrivate() {
		return netip.Addr{}, fmt.Errorf("expected-lease4 requires one private IPv4 address, optionally /32")
	}
	return address, nil
}

func isRequestedPrivateIPv4(address netip.Addr) bool {
	if !address.Is4() {
		return false
	}
	b := address.As4()
	return b[0] == 10 && b[1] == 67 &&
		(b[2] != 0 || b[3] != 0) && (b[2] != 255 || b[3] != 255)
}

func parseRequestedLease4(raw string) (netip.Addr, error) {
	raw = strings.TrimSpace(raw)
	if raw == "" {
		return netip.Addr{}, nil
	}
	a, err := netip.ParseAddr(strings.TrimSuffix(raw, "/32"))
	if err != nil || !isRequestedPrivateIPv4(a) {
		return netip.Addr{}, fmt.Errorf("request-lease4 requires one 10.67 IPv4 host, optionally /32")
	}
	return a, nil
}

func expectedClientLease4Matches(expected, assigned netip.Addr) error {
	if expected.IsValid() && expected != assigned {
		return fmt.Errorf("server assigned IPv4 %s; expected %s (check the device reservation)", assigned, expected)
	}
	return nil
}
