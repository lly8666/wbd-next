# H3310 — Windows optional WinDivert network-layer carrier candidate

User requested a performance-oriented compatibility path for AX200/Wi-Fi or USB NICs where WinXDP is unavailable; keep one shared Windows Rust TCP/FEC/Game owner, no old release compatibility requirement. Scope: one explicit selectable L3 carrier, no experimental performance policy or server protocol change. Central H3309 remains unchanged pending actual qualification.

* Official WinDivert v2.2.2 NETWORK L3 API, separately pinned stock driver/package. Its outbound injection ignores IfIdx; the physical route must be selected/checked before cold TLS and remain correct under Wintun routes. Official docs: https://reqrypt.org/windivert-doc.html.
* Driver is independently qualified in Hosted Windows once: run 52254003821, artifact 18033620677. Actual UDP localhost capture and reinjection complete, no security setting changes. Driver Authenticode valid; original DLL unsigned and exact pinned official digest. Workflow summary PowerShell command subsequently failed after proof; no physical NIC claim.
* XDP retains original native UMEM/frame path and wire accounting. WinDivert uses pure IP records and same RX/TX workers; backend-specific platform batch loan selected at attach. Typed carrier_kind appended to same-package native ABI, no protocol field. Existing native cold ABI stays separate from WinDivert open/read/write/close. Normal and Game share carrier adapter. Physical accounting retains original Ethernet-on-wire estimate even when no user-mode L2 header exists.
* Full TRUE/complete WinDivert send is a valid kernel submission, not physical completion. Official v2.2.2 sys/windivert.c#L2602-L2698 can soft-fail an interior packet and still count processed bytes; failed batch is generation error, no fabricated prefix/M4 receipts or replay of uncertain ciphertext. No per-connection scheduler rewrite.
* First milestone explicit compatibility mode only. No native make-before-break in this milestone; Go full-generation rotation/reconnect scope must be correct. Normal source and Game smoke plus no-probe build, IPv4/IPv6 DNS/route, controlled throughput and real AX200 remain acceptance prerequisites.

```feature-impact
{"kind":"updated","ids":["windows-native-transport"],"reason":"H3310 adds explicit native IP-only WinDivert candidate alongside untouched WinXDP defaults; actual integrated test results remain pending."}
```
