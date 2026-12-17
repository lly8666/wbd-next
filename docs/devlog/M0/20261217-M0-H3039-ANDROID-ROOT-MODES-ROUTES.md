# H3039: Root Android mode and UID route qualification

Reuse the exact H3038 Android and Linux native binaries. The
[Normal4 baseline](https://github.com/lly8666/wbd-next/actions/runs/50036645434)
demonstrates ordinary unbound App traffic, authenticated lease/IPv4 source,
private Wi-Fi controls and joined Stop. Preserve earlier red receipts; the
same run also passed the non-foreground control.

Independently exercise Normal Fixed6/Auto, Game2 Off/Fixed6,
Game4 Off/Fixed6 and outer IPv6 Normal with QoS high/small-strict. Require
unbound ordinary app source, exact TCP hashes/EOF, four UDP echoes,
corresponding live FEC/Game/QoS readback and owned Stop. Do not count
physical comparisons or configurations only.

Separate route lane: two real ordinary UID packages, single/group/all
CLI, meaningful non-delivery and private Wi-Fi direct control; no change
to kernel protections. Physical ARM64, APK Root Manager consent, actual
button Start/Stop and the old full feature set are distinct work.
No protocol, authentication or product changes in matrix replay.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Stage scoped Android root modes and two ordinary UID route qualification without changing the product or Android permission policy."}
```

[Run 50037705006](https://github.com/lly8666/wbd-next/actions/runs/50037705006):
three IPv4 groups (6 cases total) scope-qualified with real ordinary-app
full duplex hashes/EOF, UDP4 and exact Stop. Fourth group enters native
IPv6 client TX after real IPv6 TLS/lease, and fails before the Android
owner or UID App starts; server does apply high/small-strict. Source
limits Android egress to IPv4, so this is not the earlier WLAN App EPERM
and does not close IPv6. Fix native carrier parity separately in H3040.

[Route run 50038116521](https://github.com/lly8666/wbd-next/actions/runs/50038116521)
scope-qualified all three root CLI modes with stock x86_64 and true
independent UIDs: 1/2/60 exact owner rules. Single A and all-with-B-excluded
both show A's authenticated TUN flow and zero TCP/UDP arrivals for B at
the tunnel-only target. Group shows both UIDs' full hashes/EOF; both
retain private direct WLAN connectivity on the physical address. Every
mode stops both native owners and the exact kernel policy returns to
pre-session state. The real APK was installed only to read its true
ordinary app ID on that isolated emulator, not launch its Root Manager.

The separate [private explicit hostname run 50038927352](https://github.com/lly8666/wbd-next/actions/runs/50038927352)
observed the Android WLAN address query the fixed local resolver for a
disposable .test record and receive the exact Linux peer address.
The CLI kept the independent configured TLS identity; original
authenticated lease, ordinary TCP/UDP and both Stops qualified.
This does not test the GUI's default Android resolver, broader app/system
DNS interception, TCP53 truncation recovery or a physical device.
