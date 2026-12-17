# H3029 — optional Linux-server IPv4 UDP Full Cone NAT

User requests Full Cone NAT as an independent M0 task; Android research paused. Base experimental `99386c62dcabbabb228be1c031861ab2cc183662`, H3028, PR #80. No main merge, release, general RAW retest or physical deployment.

A single server-owned mode `--full-cone` / managed `"full-cone": true` scopes only authenticated TUN IPv4 UDP translated on the selected Linux underlay. Default MASQUERADE is unchanged; enabled keeps it for non-UDP. Standard Linux nftables and nfnetlink_queue; userspace allocates once per internal IPv4 socket tuple, reserving the external port with a bound kernel UDP socket. Whole-map transactions preserve the address/port pair; steady packets use kernel nft checksum-aware rewrites. Movement is through existing IPv4 routing and normal FORWARD policies. A new external source may reach an active UDP mapping, not an unused port; outbound activity refreshes 120 seconds. Remove the owned table and reservations before releasing the TUN. This does not add IPv6 NAT, require client settings or affect authenticating/assigning a tunnel lease, transport carrier, wire or handshake. Needs usable stable IPv4 egress plus existing host firewall/forwarding; IPv4 upstream NAT and firewall policy remain external. No silent MASQUERADE fallback.

Initial isolated WSL kernel prototype: static-known A/B mapping equality, actual 1401-byte application check, uncontacted C received, inactive-known and unknown negative confirmed. This is not dynamic or product CI evidence. Hosted exact SOURCE stage `ipv6=full-cone-deep` is intended for default and enabled through managed real entry, two L4 leases, independent A/B/C on actual wan0 with no fixture SNAT, same-port owner isolation, TCP exact EOF, timeout and Stop/restart. Product run NOT_RUN at source freeze. Do not confuse runner/key checks with a public/physical qualification.

```feature-impact
{"kind":"updated","ids":["linux-server-udp-full-cone-nat","server-management-cli"],"reason":"Add selectable IPv4 UDP Full Cone NAT to original Linux server ownership and registered isolated lifecycle acceptance while preserving default NAT and wire."}
```
