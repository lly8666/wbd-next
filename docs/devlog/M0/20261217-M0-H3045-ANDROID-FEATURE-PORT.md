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

## Exact candidate and scoped fixture recheck

Product candidate a1b26c5d4756eb08c4e94d60cb119ce514f7f142 built both APK ABIs
and the original Linux L4 peer in [50099586687](https://github.com/lly8666/wbd-next/actions/runs/50099586687).
After four Game business modes, both IPv6 peer/QoS cases, and all three
managed-DNS modes passed, two fixed gates required narrow rechecking.
The original Normal FEC job ended at STOCK_ADB_ROOT with both profiles
NOT_RUN and no product process ready. The first China IPv4 run from this
exact source wrote all three business cases, full route Stop and returned
ordinary Wi-Fi, but did not complete the enclosing secondary fixture.
Its earlier same-core APK checks passed on 60922fb1d and 12e7dd420.
Keep both original red receipts. The resumed gate consumes the original
frozen A1 package/native/peer artifact IDs and checks their trusted
digests instead of rebuilding or replacing the original artifacts.
The harness waits for the actual intended official stock adbd UID
during its restart, without accepting a changed SELinux state.

The first pinned Normal-FEC repeat in
[50102228596](https://github.com/lly8666/wbd-next/actions/runs/50102228596)
never entered the fixture: historical fresh-qualification input guards
refused the distinct test-only harness SHA. The next repeat limits the replay
exception to this frozen H3045 product and Normal-FEC only, using separate
exact checkout trees to compare all native build and APK product inputs
before running; the typed result discloses both identities.

Pinned replay validation is also applied at the shared native provenance
gate, not just at command intake. Android and Linux binaries must match
their own checksums and original ELF/ABI expectations, and the private
replay root compares every native and APK input tree. A rejection before
these checks cannot count as a product failure or successful retest.

The original Normal Off and Fixed system-DNS business receipts passed
within the combined job, while its independent profile check returned
unverified. The separate exact signed launcher test must attest DNS
Save/reopen; do not infer it from CLI or from pre-H3045 interface results.

## Controlled acceptance

All required controlled paths passed against the same A1 Android and Linux
native binaries. Maintain the failed first attempts as part of evidence:
the original Normal/FEC fixture exited before app business, the original
China IPv4 recorded three correct scenes but did not finish enclosing
fixture cleanup, and the mixed Normal/DNS job failed its GUI readback
while original Off and Fixed1 business/DNS passed. The exact signed
standalone UI completed its four DNS modes, two-upstream domain Save/reopen
and all seven transport mode-specific controls, both on the official
runner and an independent isolated x86_64 AVD. The separate actual
default profile GUI roundtrip proves the default 1350 and Auto Wi-Fi-first
policy selection as settings, not actual cellular handoff.

- [50103292347](https://github.com/lly8666/wbd-next/actions/runs/50103292347):
  China IPv4 on/off, exact match and adjacent miss, dual TCP/UDP path,
  signed 5,500 prefix package load, owned unwind and private Wi-Fi recovery passed.
- [50104813783](https://github.com/lly8666/wbd-next/actions/runs/50104813783):
  independent numeric Normal Fixed and Auto both completed actual native
  ready, authenticated IPv4 business, 1350 / effective 1265 MTU,
  near-MTU payload and owned Stop. Both endpoints requested/applied FEC;
  Android accepted 40 fixed/125 auto parity packets. Earlier
  lack of READY in the same-product fixed repeat is recorded; no code
  changed and the separate repeat did not reproduce it.
- [50099586687](https://github.com/lly8666/wbd-next/actions/runs/50099586687):
  Normal Off/Fixed system DNS business, Game2/4 Off/Fixed, IPv6 peer
  default and authenticated High/small, and native domain/direct/tunnel DNS
  are independently proved. For managed DNS, nonselected apps and
  unrelated same-destination non-DNS TCP were not diverted. DNS is proven
  in representative Normal sessions, not every mode x policy permutation.
- Real Android phone / authorized third-party Root Manager Connect,
  real cellular fallback, IPv6 inner app data, downstream hotspot, and
  QoS contention are not part of this controlled acceptance.

## Install beside the previous test APK

[50104223923](https://github.com/lly8666/wbd-next/actions/runs/50104223923)
produced a separate package, org.wbdnext.rootclient.h3045 (WBD Root 0.3045).
Both ARM64 and x86_64 retain the original A1 DEX, Go/Rust, policy assets,
and embedded source unchanged. The official ARM64 APK SHA256 is
33202ebd997668781c569885caebba0012b6e009e2be549312b82e3bfb64dd15; the
v3 qualification signature and the unchanged Android permission
declarations were verified separately. The stored 0.3044 is not replaced.

Official stock Android 15 work installed the actual previous 0.3044 and
the new APK together, retained both original launchers and distinct UIDs,
and did not request any Root permission. The new package's authorized
Root Manager grant and profile are independent. The old and new packages
still use the same underlying tunnel ownership state: disconnect one
before connecting or using Restore from the other. Physical Manager
approval and physical ARM64 runtime are not inferred from these receipts.

## Feature-card disposition

| Card(s) | Android Root disposition | Evidence required |
|---|---|---|
| android-root-client | Original lawful Android entry; real profile/launcher; new restrained styling, stable source identity; no new privilege route | Signed two ABI package, real stock GUI, app vs native/physical separately |
| client-domain-bootstrap | Retained server host field and independent literal IPv4 resolver override; literal peer hides the override | Private-hostname normal/FEC bootstrap and unrelated connected app DNS; source-locked GUI control separately |
| dns-split-ipv6 | Adapted China destination IPv4, optional grouped direct CIDRs/LAN, ordinary-app managed IPv4 DNS, and separate IPv6 peer; no false claim of tunneled IPv6 or whole-device DNS | Synthetic positive/near miss/excluded, signed APNIC readback, two independent DNS wires, UDP/TCP, unrelated TCP and Stop |
| normal-off / fec-fixed / fec-auto | Retained three ordinary modes; numerical choice only in Fixed; auto route remains default valid | Real TCP/UDP and Stop plus applied fixed/auto and accepted FEC readbacks |
| game-lanes / game-fixed-fec / game4-copy-stagger | Retained Game 2/4 off/fixed; strength only in Fixed; copy order only in Game 4 | Real L4 peer, every supported Game mode, authenticated lanes, parity data, Stop; alternate copy schedules not treated as stress-qualified |
| linux-client-qos / gui-config-feedback | Shared rank and packet policy exposed in Android own profile; no WinForms dependency | Native authenticated high/small and final default comparison, not weighted sustained load; durable profile Save/reopen |
| path-mtu-budget / generation-stop | MTU 1350 default, explicit bound saved value preserved; original Stop | Real effective TUN MTU, near-MTU UDP, profile readback, matched release of exact rules and interfaces |
| first-arrival-dedup / link-fragment-reassembly / dual-rust-tcp | Shared runtime mechanisms retained; no Android tuning added | Modes/data/near-MTU integrity exercise current built paths, not new standalone reorder/loss/stall qualification |
| tls-auth-multiclient / record-crypto / native-crypto-backends | Shared original auth and cipher selection retained; current Android Bionic/ABI validation only | Functional authenticated connections and default cipher; hardware and alternate ciphers separately measured before claiming |
| idle-rotation-keepalive / original-lane-rotation-jitter | Retain normal reconnect and optional app-owned periodic reconnect entry; no new rotation or net-policy logic | Handover/rotation need their own actual consecutive session proof plus Wi-Fi/cellular physical test; a saved setting is not acceptance |
| startup-flow-padding / outer-opportunistic-repair | No H3045 adaptation to traffic appearance or outer loss mechanism | Standard business at existing configured defaults, no new validation claim |
| android-vpn-shell | Separate app and privilege model; not part of this Root request | Not applicable |
| arm64-targets / linux-raw-tun / linux-server-udp-full-cone-nat / linux-tcp-splice-proxy / openwrt-package / server-management-cli / windows-native-transport / windows-network-wal / windows-portable | No phone setting or port for platform/peer-side feature cards | Linux server fixture is a peer, not Android NAT/driver/service or Linux RAW qualification |

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Refresh Android presentation and scoped DNS, restore China IPv4 and domain/direct/tunnel DNS along the owned product path, and verify compatible profile migration without changing Android Private DNS."}
```
