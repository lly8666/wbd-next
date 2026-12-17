# H2996 — IPv6 outer carrier implementation, initial shared wire and budget

H2995 actual default source 04accca7c0ee48313a47818c37a2aab50133287e: user-authorized PN4096 at Game initial/rekey and Middle NODELAY already on branch. H2992 final attempt2 20/20; no new product default change here. Main2b6eed3, PR80 Draft; H2995 governance49865570053 PASS. Previous cursor was stale H2994; recover to actual head.

User scope: Linux/Windows clients may reach server via native IPv6 outer TCP-like with original TLS 1.3 cold admission and existing Rust owner, not an added TCP stream, not IPv6 inner VPN. Existing IPv4 bytes, routes, Wintun/TUN IPv6 skip, IPv4 lease and application protocols unchanged.

Actual initial implementation: typed full128-bit IPv6 tuple, complete fixed40-byte IPv6 header + original TCP-like DATA/ACK/SACK; real IPv6 pseudoheader checksum, frozen record header-only scatter/in-place and fast AEAD-gated parse. Same option/sequence/replay semantics, no added controller or hot-path allocation. Separate family-specific FrameBudget using shared deductions, IPv6 base40, min1280, default peer MSS1220; normal IPv4 derive still base20/536/576. 1460 outer gives record1400 and inner1369/1355/1353/1338 (normal/fixed/game/gameFEC), not double subtracting the 20B. Unit tests written, NOT_RUN at freeze. No product caller selects IPv6 yet. No new public config or production activation in this source.

Remaining required implementation before end-to-end claim: original Go SYN/cold port/association 128-bit tuple and TLS address, protected handoff and native FFI scopes, Linux AF_PACKET/AF_INET6/AF_XDP routes/NDP and filters, Windows actual GetBestRoute2/IPv6 interface MTU/neighbor/WinXDP exact tuple & ethertype, same existing DNS bootstrap query A/AAAA (no system resolver fallback) and configured hostname vs selected numeric peer, family-specific actual MTU call and cold watcher (no extra owner). Numeric IPv6 and AAAA-only domain, IPv4 retained preference for dual records, server exact IPv6 bind; route selection once per cold generation, existing Stop before reselect; no inner IPv6. Need a single real IPv6 end-to-end smoke only after all wiring; no claim on wire-only tests. Explicitly partial, preserve original IPv4 path.

```feature-impact
{"kind":"none","ids":[],"reason":"IPv6 outer wire/MTU implementation only, not product-activated; no user-visible capability or default change."}
```
