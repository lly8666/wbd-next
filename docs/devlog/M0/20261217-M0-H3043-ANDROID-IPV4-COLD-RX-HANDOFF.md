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

## Exact controlled qualification

Run 50073668058 uses source 7d17adecd. The supported Normal IPv4 hosted
business job 154378308266, attempt 1, observed the retired original Go RX
inside DATA_HANDOFF and all 11 authenticated startup closures, successful
ordinary app TCP hash/EOF and UDP, and owned Stop/TUN/UID cleanup. The
separate ordinary-UID kernel test passed both previous-filter conditions;
no Ethernet prerequisite is added to the dedicated receiver path.

ARM64 official artifact 17126431281, standalone APK SHA-256
`fac744af5084a8fb322880a2204163bd495a89ea963da989041a04acd99374b5`
and 8,241,903 bytes; independent AAPT2 identity and APK v3 validation
passed. Both 16 KiB-aligned native files were compared bytewise against
the exact build asset digests. The official x86 APK also installed and
actually opened on a private unprivileged stock AVD beside the intact
H3042 package.

This closes the controlled candidate gate only. The reported physical
case is open until an authorized Android 16 activation produces a new
witness. Do not equate the unprivileged GUI check with Root Manager or
actual packet delivery.
