# H3045: Android feature mapping and release interface

Base H3044 cursor `84be9284380a411e3cc1df7b52351479c854245b`, tested
source `327ba039d99d102d9feeacd6bc2bad1ae742e8e3`. The old usable Android
Root product reference is `1a681f159fbd6eb2bccb9502c76ba415a4ea3aa2`;
the latest desktop/server experiment remains `0553189dd`. A feature
is not called available just because it appeared in the prior form.

| Owner scope | Applicable capability | Definition of done |
|---|---|---|
| Android presentation | Actual launcher/connection, server profiles and Save, application choice vs route policy, DNS/transport fields in scope, plain status and diagnostics | Original APK and real stock launcher interaction; separate root/live business evidence |
| Android routing | Single/group/all scope, IPv4 manual & LAN direct, optional built-in China address set | Same owner, actual route/peer traffic, excluded UID and unwind; no DNS policy shortcut |
| Android resolver | Existing system default, server hostname bootstrap, scoped optional tunnel/physical/CN managed DNS | Independent two local authorities, same Android scope, both UDP/TCP, explicit rules, unrelated traffic, default and Stop |
| Existing Android transport | IPv4/IPv6 peer, Normal/Fixed/Auto/Game2/Game4, supported FEC, MTU, QoS, copy schedule, separate CA and original Stop | Retain product paths; verify affected scopes, not every Cartesian combination |
| Separate qualifications | Existing per-platform maintenance/rotation, downstream sharing, IPv6 inner routing/relay | Require actual ordinary-owner instrumentation and private device topology; do not infer from Linux/Windows ports |
| Outside Android app adaptation | WinXDP/Wintun/WAL, Linux L4/splice/server NAT/management, OpenWrt packages, traffic appearance controls | No new exposure or claim; keep original execution paths unchanged |

The first H3045 checkpoint refreshes the release UI and restores the original
CN IPv4 input into the existing private application FIB. The option is separate
from DNS and only shown in split routing when the signed APK has the asset.
Default full tunnel, original Android system resolution and existing outer
protocol remain unchanged. Source-locked offline snapshots are derived from
[APNIC's allocation archive](https://ftp.apnic.net/stats/apnic/2026/)
and the [pinned Domain List Community release](https://github.com/v2fly/domain-list-community/releases/tag/20261216140025).
APNIC is allocation data, not authoritative endpoint geolocation.
The domain snapshot is packaged for later managed DNS work; it is not enabled
by this checkpoint.

The Linux owned route probe verified actual TCP/UDP paths for a synthetic
CN prefix and a manual prefix, plus unmatched/excluded baselines and exact
Stop cleanup. It is not a claim about a real Android ABI, physical phone or
public destination. The new UI-only APK was launched on isolated stock API35,
SELinux enforcing and shell UID2000, and renders the new home; its separate
launcher receipt does not claim full native Connect or persistence. Android
native ABI builds, signed asset parity and the targeted use-path fixtures
are pending. H3044 remains the last scoped Android business qualification.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Refresh the Android launcher, introduce native owned China IPv4 destination routing and signed offline source assets; keep default/system DNS and explicit qualification boundaries."}
```
