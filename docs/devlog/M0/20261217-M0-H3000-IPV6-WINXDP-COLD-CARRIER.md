# H3000 — IPv6 native WinXDP cold carrier and Ethernet scope

H2999 source c6a61bf8cda7011b61885999d47600a0fc6f7b35 automatic TUN MTU retained; remove an unused Go import introduced by the refactor. No new user inner MTU configuration. Actual Windows WinXDP SDK v1.4.0 published/external/xdp/program.h confirms XDP_MATCH_IPV6_TCP_PORT_SET and IN6_ADDR Ipv6. New explicit cold entry selects the IPv6 rule on the same RX/TX ring, native/generic policy, port reservation, bitmap rotation, Stop. Original pinned Go Npcap codec now supports complete IPv6 Ethernet/TCP cold tuple, not fake IPv4; canonical Windows assembly pinned original b8ad7d7 and exact result. Rust Ethernet outer helper leaves Wintun IPv4-only. Tests authored, NOT_RUN. Existing production attach still IPv4-only: physical route/NDP and original authenticated M4 128-bit handoff and steady Normal/Fixed/Auto/Game owners remain to wire, as does Linux Go raw socket path. No incomplete product activation, no new carrier owner or data-plane FFI. No physical deployment.

```feature-impact
{"kind":"none","ids":[],"reason":"IPv6 cold WinXDP and Ethernet building blocks, not yet selected by the public product."}
```
