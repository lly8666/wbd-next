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

## Qualification of product `39f2a89e8fcddd2a3ffb82ef6301001a642c17a5`

[Original run 51011965254](https://github.com/lly8666/wbd-next/actions/runs/51011965254)
built and verified signed ARM64 and x86_64 APKs. Original ARM64 APK SHA-256:
`6d8c2916fbf18b58a870969ca2420e096a1c2735d80229d19e92c952a638e962`.
The Linux isolated fixture observed ordinary IPv6 accept, reject, and native
L3 TCP/ICMPv6 observations. The signed x86_64 payload authenticated over
stock API 36's isolated Wi-Fi to a peer on TCP 53; the selected-link sample
saw the SYN, one receive and one SYN-ACK. Real queries reached the expected
unmanaged/managed DNS paths, including Stop restore. The Android job then
failed to recognize the system DocumentsUI Save control after calling the
app export. This is not a pass for the complete GUI export. The follow-up
reuses the original signed APK and actual native counters on another clean
AVD, rather than rebuilding or rerunning the network. No carrier, physical
Android device, Root manager or modem was tested.

### Scope review: IPv6 protection and an outer cellular cold start

Application IPv6 restrictions exclude Root; hotspot IPv6 blocking applies
to forwarding, not Root's local outer traffic. New app, system DNS and
tether rules install after authentication; the early IPv6 disable applies
only to the owned TUN, and the early carrier filter only matches outgoing
RST. Normal DNS port-53 interception has the exact current Root carrier
exception when the peer uses TCP 53. A stale rule from another local
address could matter only in that narrow case; a tracked stale DNS journal
is reconciled before a hostname cold start, and UI cross-network redial
stops the old session. The field report did not include the peer port or
a full operating-system rule snapshot. It provides no evidence for that
corner case and no evidence that a new WBD protection rule caused the
reported pre-SYN-ACK failure. Retained all protection rules unchanged.
