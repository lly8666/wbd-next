# H2999 — automatic inner TUN MTU across outer families

User explicitly reiterates TUN MTU must be calculated from configured outer MTU. No inner MTU setting, fixed IPv6 inner value, or separate FEC deduction. Keep the existing configured default 1460, existing IPv4 behavior, and actual physical MTU + raw peer MSS + agreed record cap + active mode. Linux initial and path-generation preparation share one Rust budget call path; authenticated callback uses the same family and OS-applied TUN readback. Windows cold startup, actual SYN and receive offer helpers now accept family internally, reuse the same Rust IPv6 ABI; legacy v4 wrappers remain. Windows product family selection still requires full native attach/underlay wiring; no premature activation. IPv6 1500/1460/1280 and peer/record limits tested by authored Go regression, NOT_RUN. H2998 governance failed due missing declaration; corrected here without rewriting history. No production workflow dispatched for incomplete IPv6 path.

```feature-impact
{"kind":"none","ids":[],"reason":"Internal family-aware automatic MTU wiring; IPv6 public transport still not active and no new configuration."}
```
