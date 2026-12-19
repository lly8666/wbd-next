package v4productcli

import "sync/atomic"

// Only authenticated IPv4 configuration with successful kernel readback pins
// an owned TUN lease. A local placeholder and failed connection attempts do not.
type ownedIPv4LeaseState struct {
	verified atomic.Bool
}

func (s *ownedIPv4LeaseState) markVerified() { s.verified.Store(true) }

func (s *ownedIPv4LeaseState) keepForGeneration(game, overlap bool) bool {
	return overlap || (game && s.verified.Load())
}
