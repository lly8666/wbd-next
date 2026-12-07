# H2785 — receive H2784, finish obsolete business NAT surface

H2784 47734391544 exact frozen 1da7bb2 PASS, independently audited artifact16022104569 CRC, SHA256, all three pcap up/down sequence sets and actual application sets. All112497 exact, no capture loss, crossed TCP and five rotations/Stop. Original H2781 FAIL preserved, cause not reproduced, no product repair claimed. Stop broad repeat and speculative queue changes. See docs/evidence/M0/20261207-H2784-GAME4-OFF-UDP-IDENTITY-RESULT.json.

The remaining DirectTcpNat live caller is the DNS/TCP actor. Remove test-only old business constructor and port range, generic capacity/range fields, unused real_dst/last_seen_ms metadata, and borrowed copy APIs; retain fixed DNS256 and DNS port range49152..64000, original in-place address/checksum handling and kernel NAT lifecycle. Removed target equality was implied by actual caller passing the same packet destination as real_dst. Keep type/file names to avoid unrelated churn. Update DNS-only tests for actual 256 quota, existing tickets, exact inverse addresses/ports and checksums (including large payload), miss and FIN/close lifecycle; existing native Windows-ready build runs both modules. No external CLI/ABI, DNS behavior, business TCP, FEC, TLS, outer protocol changes. H2785 native verification pending, real DNS business qualification separate. No main integration.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Accept H2784 scoped replay and delete remaining business NAT-only API; retain live DNS NAT."}
```
