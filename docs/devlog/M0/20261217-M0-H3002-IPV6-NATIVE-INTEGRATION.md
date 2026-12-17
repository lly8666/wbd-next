# H3002 — integrate native IPv6 outer addressing

H3001 source 7a62e8051db30aa49f9072ff1b57f87274dc2415 Actions 49953861569 FAIL: Windows original Go tests for IPv6 association, AAAA, complete WinXDP tuple and port rotation passed, then Rust E0277 from slice→IpAddr; native Linux x64 and arm64 E0277 in the H2996 Frozen test double. Use the owned fixed-width IPv4 field and provide Clone in the test. This is not an IPv6 application result.

Linux and Windows select literal or physical DNS (A preferred, AAAA-only eligible) endpoints at generation boundaries. Public Linux server binds the selected address; original Linux raw/AF_PACKET and L4 COPY, Windows route/NDP and WinXDP now use full addresses. The authenticated handoff drives Normal / Fixed / Auto / Game, including lane replacement. Existing TLS, crypto, delivery ordering, ACK algorithms and FEC unchanged. Family-correct wire overhead and the current profile constrain the original automatically derived TUN MTU. Existing Windows ABI preserved for V1–V5, with an additional private Game budget entry. No tunneled IPv6, no shared transport fallback.

Intent M0-IPV6-H3002: only experiment/m0-dual-rust-tcp, registered manual workflow 422279122, expected_source and harness = this commit's SHA, stage smoke. Compile once per ISA and exercise original applications against controlled Linux namespaces and Windows/WSL, starting with IPv6 Normal, IPv4 Normal and IPv6 Game2/Fixed6. Check original TLS, actual path MTU, TCP exact hash and EOF, UDP and owned Stop. Additional modes reuse verified same-source artifacts if applicable. NOT_RUN at source freeze. No physical deployment / main / release.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","dns-split-ipv6","path-mtu-budget"],"reason":"Wire native outer IPv6 through selected public endpoints, original protected owners and family-aware automatic TUN geometry; keep inner IPv4 and IPv6 skip unchanged."}
```
