# H3043: preserve the historical dedicated Android IPv4 cold RX handoff

A physical Android 16 Normal IPv4 startup reached an authenticated IPv4
lease, started the Rust native receive loop, and finished the cold RTO.
The H3042 safe export then reported DATA_HANDOFF failure before UID routing.
No device identifiers, addresses, raw errors or receipts are stored here.

The older Android product `1a681f159` retired its dedicated Go IPv4 receive
socket at exactly this boundary. It did not require an Ethernet-specific
kernel receive-port filter, which an Android interface need not have. The
M0 port lost this Android branch and treated the dedicated donor as a
shared Linux listener, which explicitly refuses that case. Restore the
Android-only IPv4 Normal receiver retirement after original authentication,
true Go Detach and the independently attached native owner. No fallback is
attempted on a kernel error. The actual handset socket prerequisite or
errno was not in the safe export; confirm this candidate on the device.

Restore the historical drop-all filter on only the obsolete owned Go RX
socket. Leave the separate Go TX descriptor and its verified final bootstrap
ACKs intact, preserve the native scoped receiver/UID gate/Stop and do not
change anything visible on the wire. No changes to Android grants, Linux
server, IPv6 or Game mode. This is not a security-policy bypass.

A host kernel regression tests both a prior filter and no Ethernet port
filter, showing the former shared path rejects the latter while scoped
retirement leaves the independent sender intact. Reuse the exact hosted
Normal IPv4 ordinary-app TCP/UDP/hash/EOF and owned Stop gate; also require
an explicit fixed native retirement witness inside DATA_HANDOFF. No repeats
of unrelated IPv6 High and no raw log uploads. The separate ARM64 WBD Root
Handoff candidate must not overwrite either previous APK or take their
configuration or Root Manager consent. No server upgrade is required just
to try this local client fix with the same already authenticated settings.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Restore the historical dedicated Android Normal IPv4 receive-owner handoff, and qualify a separately signed side-by-side candidate."}
```
