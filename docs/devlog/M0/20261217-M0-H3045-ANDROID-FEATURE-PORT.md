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

The new interface groups connection, servers, applications, and settings.
Application scope, IPv4 routing, runtime App DNS, and server bootstrap are
independent choices. Connection shows one primary Connect/Disconnect control.
Options that belong to a mode stay with that mode. New DNS status differentiates
the edited configuration from this connection's verified native policy;
the APK exports fixed mode/status labels only.

- Initial signed ARM64 and AMD64 package build:
  [50094749859](https://github.com/lly8666/wbd-next/actions/runs/50094749859).
  The exact early signed x64 APK rendered/operated the China IPv4 option in
  a stock API35 AVD without root. The asset is APNIC allocation space rather
  than endpoint geolocation. The domain snapshot comes from the
  [source-locked Domain List Community release](https://github.com/v2fly/domain-list-community/releases/tag/20261216140025).
- The first combined AVD run [50095881356](https://github.com/lly8666/wbd-next/actions/runs/50095881356)
  failed initialization on an upload-action pin typo, not product runtime.
- [50096853766](https://github.com/lly8666/wbd-next/actions/runs/50096853766)
  proved China IPv4 off/on in real private stock Wi-Fi and L4 business:
  two matches moved to direct and neighboring traffic remained in the
  authenticated tunnel, with exact TCP/UDP payloads and full Stop. Also
  loaded and removed the authentic signed APK's 5,500-prefix dataset
  without contacting any public IP. The parallel UI job failed before
  installing the app, because a remote-socket selector cannot start adb.
  The corrected local adb port was independently proved in a private namespace.
- [50097104264](https://github.com/lly8666/wbd-next/actions/runs/50097104264)
  proved optional by-domain DNS through the actual resolver of a
  selected ordinary App against two independent authorities. China names
  used Wi-Fi; other names, including NXDOMAIN, used the authenticated tunnel.
  Both UDP truncated responses retried on the intended TCP path, no query
  crossed, the excluded App stayed physical, non-DNS TCP to the same
  destination stayed routed normally, and both policies/owners were
  removed. Original TLS, inner data transport and Linux L4 are unchanged.

The signable Android interface preserves the explicit choice and resolver
values from a compatible prior IPv4 profile without re-enabling legacy
switches; ambiguous profiles remain editable before Save. The final scoped
CI matrix retests one exact build: both package ABIs; actual signed launcher,
seven transport menu choices and DNS Save/reopen; seven IPv4 transport modes
and system DNS; IPv6 peer plain/default QoS and High/small; China IPv4;
CN DNS and separate direct/tunnel DNS. It does not make claims about
physical Android ARM64 Root Manager, real cellular, inner IPv6, hotspot
forwarding, capacity QoS, or current handover/timed reconnection.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Refresh Android presentation and scoped DNS, restore China IPv4 and domain/direct/tunnel DNS along the owned product path, and verify compatible profile migration without changing Android Private DNS."}
```
