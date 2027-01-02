# H3449 Android virtual product glue (experimental)

This first change declares the explicit virtual Normal client path but cannot
activate it. Default builds implement a reject-only virtual type; the actual
Android tag requires H3448's same-DSO opaque carrier and H3441's real native
virtual startup API. No dummy native symbols, fake interface index or fake
authentication, and no second TLS/M4 implementation.

The original runClient retains physical behavior when virtualClient is nil.
The new private state uses an actual virtual cold reader, separate inner TUN
provider and no Root RST/route/legacy system VPN callbacks. Original association,
SYN/MSS, cold bootstrap RTO, policy, native admission, options, Health and Stop
are reused. On real protected admission the virtual branch joins RTO and the
cold gate before actual Detach, retains immediate two original ACKs, prepares
the authentic Rust owner, acquires and binds the real inner lease/TUN/shared
reader, then consumes virtual carrier and starts its original M4 owner. Late
ACK guard begins only after actual start and joins/revokes before original Stop.
If Stop cannot prove drain, the host must retain owned resources rather than
closing/replacing them. The explicitly tagged Android entry and concrete gate/carrier adapter use
H3448's agreed shared-DSO Go contracts, and do not link/activate independently
without that actual source and H3441's native implementation. No tagged
runtime claim is made until merged and tested. The public default build remains
reject-only. RunAndroidVirtualClient uses actual DORA Info.Guest and effective
min(HostMTU,ConsumerCap), actual numeric peer/ports, original local route key
and persistent installation identity, verified TLS and the existing budget.
No guest physical route PMTU is inferred; underlayBudgetMTU stays zero.
Provider receipt is emitted only after exact FD/Java observed lease/MTU matches;
M4 READY is separate and requires real original engine start.
```feature-impact
{"kind":"none","ids":[],"reason":"Experimental explicit virtual product glue is inactive in default builds and has no registered real native entry yet. Existing rooted/physical client, server and Windows behavior are unchanged; no rootless feature claimed."}
```
