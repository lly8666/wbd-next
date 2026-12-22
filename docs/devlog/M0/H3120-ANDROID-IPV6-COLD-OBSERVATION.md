# H3120 | Android IPv6 cold-link diagnostic

0.3118 Android 16 field evidence (private; no original text in Git): only
cellular starts in the supplied tail. Hostname produced an IPv6 peer and the
native L3 cold socket opened. The first send call succeeded. No matching peer
or SYN-ACK was observed, and no authentication or traffic takeover occurred.
Absence of an application-stage server log cannot establish absence at its NIC.

This diagnostic build adds a passive, per-attempt observation on the existing
Normal IPv6 cold path. It counts only selected TCP endpoint headers and
attributable ICMPv6 quotes on the selected device, and closes before TLS
starts. No extra network request, connection behavior, timeout, handshake,
certificate or policy changes. If unsupported, the observer is reported
unavailable and the original client continues unchanged. Native L3 kernel
transmit copies are **not** modem, wire, server, or delivery proof. Counts
cover IPv6 base headers, and exclude unobservable/extension-header traffic.

The Settings → Diagnostics and recovery → Export diagnostic text path records
up to eight attempts from the current start: timestamp, local source port,
interface index, elapsed time, send/accept and observed request/response
counts. No addresses, packet/payload bytes, credentials, or other app data.
The local port and timestamp can be compared with owned server-side
connection counters if the distinction beyond the phone is necessary.
Do not treat this diagnostic build or the Android emulator as a field fix.

```feature-impact
{"kind":"none","ids":[],"reason":"Add bounded, header-only diagnostics to the existing experimental Android Normal IPv6 connection attempt and preserve the existing feature behavior."}
```
