// Package reconnect keeps the cold recovery attempt ledger independent of a
// platform's network owner, route watcher, and transport.
package reconnect

import "time"

// Budget is owned by the single cold recovery supervisor. A limit of zero
// permits unlimited retries. The initial attempt is not a retry. Only an
// actual authenticated READY resets an episode, not a DNS reply or route change.
type Budget struct {
	limit int
	used int
	min time.Duration
	max time.Duration
	nextDelay time.Duration
}

// New takes the nonnegative limit checked by the option parser. Omitted or
// inverted duration values retain the previous native default range.
func New(maxAttempts int, min, max time.Duration) *Budget {
	if min <= 0 {
		min = time.Second
	}
	if max < min {
		max = 30*time.Second
		if max < min {
			max = min
		}
	}
	return &Budget{limit: maxAttempts, min: min, max: max, nextDelay: min}
}

// Next reserves one additional attempt after a failed operation. Delay is
// doubled to the configured cap. At the limit the ledger is left unchanged.
func (b *Budget) Next() (attempt int, delay time.Duration, ok bool) {
	if b.limit > 0 && b.used >= b.limit {
		return b.used, 0, false
	}
	// A saturated diagnostic counter must never wrap or terminate unlimited recovery.
	if b.used < int(^uint(0)>>1) {
		b.used++
	}
	delay = b.nextDelay
	b.nextDelay = b.double(delay)
	return b.used, delay, true
}

func (b *Budget) double(delay time.Duration) time.Duration {
	if delay >= b.max || delay > b.max/2 {
		return b.max
	}
	return delay * 2
}

// Resume carries a validated already-used retry count across an exact cold
// launcher/native ownership handoff, without giving the new process a fresh
// budget. The next delay follows from that count in O(log(max/min)) time.
func (b *Budget) Resume(used int) {
	b.used = used
	b.nextDelay = b.min
	for n := 0; n < used && b.nextDelay < b.max; n++ {
		b.nextDelay = b.double(b.nextDelay)
	}
}

// Reset after authenticated READY begins a new independent failure episode.
func (b *Budget) Reset() { b.Resume(0) }

// Attempt returns the current retry attempt count (0 for the initial attempt).
func (b *Budget) Attempt() int { return b.used }
