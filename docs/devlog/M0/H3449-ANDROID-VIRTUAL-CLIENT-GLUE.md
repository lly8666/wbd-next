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
closing/replacing them. Actual virtual carrier binding/start and typed rootless
entry are added only after the H3448/H3441 ABI is available.
```feature-impact
{"kind":"none","ids":[],"reason":"Experimental explicit virtual product glue is inactive in default builds and has no registered real native entry yet. Existing rooted/physical client, server and Windows behavior are unchanged; no rootless feature claimed."}
```
