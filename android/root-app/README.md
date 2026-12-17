# WBD Android root edition — M0 experiment

This is the historical `android/root-app` entry (`org.wbdnext.rootclient`),
not the separate VpnService shell. It requires a phone that is already
managed by its owner with an authorized Root Manager. Open the app and
authorize it in the manager only if you trust the build and intend to use it.
The app cannot install or provision root, does not modify Android security
policy, and does not expect a default global privilege grant.

This branch keeps the old profile storage, Android startup/foreground UI,
physical Network/UID selection, and exact owner-generation Stop model where
supported. The UI addresses the current M0 server using a bare IPv4/IPv6
address or hostname and an independent official TLS identity. The new
`dns.direct` is a single optional numeric resolver for server hostname
bootstrap, not the old Android app/system DNS interception. New profiles explicitly keep Android system DNS; the app does not promise to tunnel OS DNS. Existing profiles with an old intercepted DNS mode require the user to pick a supported mode, rather than silently changing DNS policy. QoS settings are
`client-priority` (normal/low/high) and `packet-scheduler`
(flow-fair/small-strict); those must negotiate with the existing M0 server.
Linux Full Cone is not a switch in this app.

Scope at this checkpoint is development: a saved profile is not a connected
mode. Normal/Fixed/Auto/Game2/Game4, each implemented route mode, native
IPv4/IPv6 outer paths and Android process Stop must be qualified separately.
Legacy DNS interception, hotspot forwarding, in-tunnel IPv6 and any hook
requiring unsupported platform policy are not quietly enabled; an existing
profile selecting an unported part is rejected before starting native.
An independently tested previous APK does not establish that this branch
passes the same cases.

## Test build

`ci/build-m0-root-apk.sh` assembles the exact source with JDK 17 and Android
SDK 35. APKs are debug-signed for isolated qualification, not production
signer compatible. `WBD_ANDROID_APK_MODE=ui-only` makes an intentionally
separate `org.wbdnext.rootclient.uitest` package without native payload.
A native build supplies same-source Bionic Go/Rust artifacts plus verified,
licensed bundled data, in exactly one Android ABI directory. Never install a
qualification artifact over an existing product or reuse unverified native
bytes from old APKs.
