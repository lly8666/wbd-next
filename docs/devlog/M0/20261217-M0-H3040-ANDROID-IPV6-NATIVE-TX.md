# H3040: Android outer IPv6 native owner TX parity

H3039 exact [IPv6 failure receipt](https://github.com/lly8666/wbd-next/actions/runs/50037705006/artifacts/17106993669)
proves private IPv6 path, original TLS/lease, and Linux L4 authenticated
priority/scheduler. Android Rust starts RX and errors before its QoS
readback or owned UID route. Android GoFlow::open_tx explicitly rejects
IPv6; the shared IPv6 data/ACK TX methods currently require Linux L4.
This is not a security policy rejection or an App socket error.

Port only the existing scoped IPv6 presentation TX to Android's authorized
kernel socket, corresponding to the established Android IPv6 cold path.
Keep existing authenticated source/peer/device, IPv6 route and MTU budget,
original wire/TLS/PN/ACK, borrowed batch ownership, and cleanup. Do not
try to force Linux AF_XDP on mobile. Do not touch Linux L4 or Android
IPv4 behavior. Qualify a real IPv6 default QoS Normal4-business case
and a same-source IPv6 high/small-strict case through ordinary App payload
and owned Stop, with exact Android ARM64 build and IPv4 regression; no
assertion of physical handset runtime from hosted results.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Close the observed Android native IPv6 TX availability gap without altering the original protocol, current Linux L4 or Android IPv4 scope."}
```
