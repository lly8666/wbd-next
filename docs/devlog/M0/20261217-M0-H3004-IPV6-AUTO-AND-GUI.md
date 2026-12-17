# H3004 — reuse native products for the remaining Windows DNS case and GUI verification

H3003 b3c3b3eee003a7d19da0d28352d2bc088e6a0284 run 49956554776 attempt 1 FAIL: all 16 Linux and 7 of 8 Windows/WSL cases passed (including the H3002 route and capture failures). Reviewed all 29 artifacts against GitHub digests and the actual product hashes. Windows Auto job 153983620952 had A/AAAA TX accepted but no reply at WinXDP and no matching request on the WSL resolver. No TLS or application result there. Linux Auto used real A NODATA then AAAA.

No product change. Supply actual WSL guest/interface identity for existing DNS bootstrap as in H2053 (H2058 receipt 44001081299) and H2929, not a static neighbor and not a replacement for native IPv6 NDP. Keep product /32 ownership, TLS, MTU and Stop checks. Separate WinForms profile check uses original product configuration path without launching the network or installing drivers.

Batch intent M0 / M0-DUAL-RUST-TCP: experiment/m0-dual-rust-tcp, kind=functional, seed=0. Both one-sample jobs reuse exact native H3003 source_sha and artifacts from 49956554776. Harness H=commit containing this entry. (1) 422279122 outer-windows-auto-base-<H> supersedes H3003 failed Windows Auto only, IPv6 AAAA physical DNS, original WinXDP and Linux server, OS MTU, UDP/TCP, wire and Stop. Freeze outputs compact sorted config SHA. (2) 415751744 outer-gui-<H>, real editor, save/reopen and native check-config, IPv4, IPv6 and hostname; digest over native_run, native_source and mode=winforms-check-config. No rerun of other arms. NOT_RUN at freeze; no physical, performance or release claim.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","dns-split-ipv6","path-mtu-budget","gui-config-feedback"],"reason":"Qualify the remaining original AAAA Auto route using the exact native build; validate current WinForms IPv6 save, reopen and automatic MTU."}
```
