# Android 0.3117 • native IPv6 and tether DNS scope

Based on the integrated Windows/Android H3116 tip. Handset evidence from 0.3112 showed two successful cellular IPv4 admissions with tether management off and a separate IPv6 start with five L3 opens, no recorded peer SYN-ACK and manual Stop. No addresses or private exports are stored. IPv6 failure occurred before managed DNS installation. The old Go path did not emit the SYN submit result its Java reader expected.

- When Android chooses the IPv6 source, check the selected Network and bound physical interface using the existing marked datagram query descriptor. UDP connect here sends no probe. A different source must still belong to that interface. Explicit sources and the valid route fallback are preserved.
- Report actual Normal SYN submission, first IPv6 receive/parse, peer and admission boundaries as fixed labels. A local send success does not prove delivery. A pre-handshake Stop does not establish Rust Stop failure.
- AOSP dns_tether (UID 1052) emits local DNS for downstream clients. Only its explicit protected TCP/UDP 53 upstream may continue through Android's normal rules. Managed tether interfaces retain their per-interface ingress DNS policy. No broad UID, root, app, port, on-device AAAA or IPv6 Internet exemption. Prior route journals reconstruct their own rows.
- Local isolated Linux tests covered both address families, UDP/TCP, positive and negative owner/mark controls, port 53 carrier and exact Stop twice. Stock native L3 TUN test passed. No Android physical pass claimed.
- Recheck native IPv6 against the same endpoint on the handset. Check a fresh dual-stack hostname on unmanaged Wi-Fi, an opted-in client and the phone independently. Repeat after Stop. Do not use an IPv4 retry to qualify IPv6.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Scope Android DNS forwarding and verify native IPv6 cold path on the selected network."}
```
