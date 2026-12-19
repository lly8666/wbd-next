# WBD Android root edition — M0 experiment

This is the historical `android/root-app` entry (`org.wbdnext.rootclient`),
with an opt-in Android system VPN scope. It requires a phone that is already
managed by its owner with an authorized Root Manager. Open the app and
authorize it in the manager only if you trust the build and intend to use it.
The app cannot install or provision root, does not modify Android security
policy, and does not expect a default global privilege grant.

This branch keeps the old profile storage, Android startup/foreground UI,
physical Network/UID selection, and exact owner-generation Stop model where
supported. The UI addresses the current M0 server using a bare IPv4/IPv6
address or hostname and an independent official TLS identity. The new
`dns.direct` is an optional numeric resolver used only when opening a server
hostname. The control is hidden for literal IPv4 and IPv6 endpoints.
### Applications and DNS

- **接管范围** selects **全局 APP** (default ordinary App UID routing),
  **仅选定 APP** (selected UIDs), or **全局系统（预览）** (the Android VPN for
  the current user/profile). The same Connect button starts the selected scope.
  Existing profiles keep their previous App choice. The system mode still requires
  Root, prompts for Android VPN authorization, and uses Normal with verified TLS,
  an IPv4 default route and system DNS. It leaves App DNS, split/bypass, sharing
  and recovery settings stored for App mode rather than applying them.
- In App mode, **Destination routing** independently chooses all tunnel or IPv4
  exceptions. Split routing can keep the local network, manual IPv4/CIDR entries
  or the bundled China IPv4 ranges direct.
- **App DNS** defaults to Android DNS. **Through tunnel** uses the selected IPv4
  resolver through the authenticated connection. **Direct** uses the selected
  network's DNS or an explicit IPv4 resolver. **By domain** sends rules matched
  by the built-in or imported list to the direct resolver; other names use the
  tunnel resolver. Only the fields relevant to the chosen mode appear.
- App DNS is for ordinary IPv4 DNS (UDP/TCP 53) in the selected apps. Android
  Private DNS, app-encrypted DNS, and unrelated traffic keep their existing
  behavior. Server hostname resolution is independent.
- A prior managed-DNS profile keeps its mode and resolvers when its original
  paired IPv4 settings have the same meaning. Review any other old options
  in Applications before saving the profile.

New/default outer MTU is 1350; explicit saved budgets are unchanged. Auto
prefers an eligible Wi-Fi link, otherwise cellular with valid IPv4. QoS settings are
`client-priority` (normal/low/high) and `packet-scheduler`
(flow-fair/small-strict); those negotiate with the existing M0 server.

This APK is an experimental Root build. IPv6 server connections are distinct
from inner IPv6 app traffic. Tethered devices are not part of its application
scope. Full Cone and Linux L4 service management are server features.
The functional receipts in the Android feature card distinguish stock
controlled tests, package verification and physical-device coverage.

## Test build

`ci/build-m0-root-apk.sh` assembles the exact source with JDK 17 and Android
SDK 35. APKs are debug-signed for isolated qualification, not production
signer compatible. `WBD_ANDROID_APK_MODE=ui-only` makes an intentionally
separate `org.wbdnext.rootclient.uitest` package without native payload.
A native build supplies same-source Bionic Go/Rust artifacts plus verified,
licensed bundled data, in exactly one Android ABI directory. Never install a
qualification artifact over an existing product or reuse unverified native
bytes from old APKs.
