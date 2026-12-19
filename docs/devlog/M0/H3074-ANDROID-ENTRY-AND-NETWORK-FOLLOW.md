# H3074 Android entry and selected-network follow-through

Baseline Android experiment c34101995d013f109debe6d5af279104ca484437. The signed
coexist package uses canonical Java component names independent of app ID.
0.3074 Test has a separate app ID from 0.3073. The ordinary App screen restores
the existing selected hotspot/USB listener, toggle and selector. Normal
all-App IPv4 software forwarding is unchanged; neither system tether startup
nor global offload settings are changed.

For automatic selection with background recovery already enabled, a changed
and validated Android default physical Network triggers the existing exact
joined Stop and cold restart, including new per-Network DNS ownership. The
default seen at Start is only a baseline, even if different from the owner's
physical Network. Another link merely becoming available, an unchanged or
stale callback, and manual selection are not migrations. Device VPN preview
remains outside this mode.
No protocol, handshake, address-family, managed DNS scope or forwarding rule
change. The 22/23 symptom (cell/Wi-Fi both outer IPv4 Ready) lacked the affected
App's DNS or connection result. This change addresses the observed code path
that ignored default changes while the old link remained alive; it does not
identify the cause of an app failing during a fresh cellular session.

Requested qualification: exact signed package on Android x86_64 and arm64,
host callback-policy cases, installed Android 16 component/entry UI and
consent denial. Device VPN through a real Manager, cellular business, hardware
hotspot and USB remain independent acceptance, not inferred from these checks.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Restore existing Android Root user controls for selected software sharing, fix qualified VPN component identity, and reuse the background cold owner when Android's validated default changes in automatic mode."}
```

## Observed result

- Frozen product `ce36b629fa3a1ff105bc691a34299a71272433de`; [50446909829](https://github.com/lly8666/wbd-next/actions/runs/50446909829) built and produced v3-signed ARM64 and amd64 0.3074 artifacts and the Linux reference build. The x86 host default-handoff decision test passed. Feature catalog 50446909938 passed. Full native business jobs were skipped.
- The first H3074 UI runs 50446659803 and 50446909829 remain FAIL for the Apps-tab selection in the fixture after the package and consent checks. [50447451722](https://github.com/lly8666/wbd-next/actions/runs/50447451722) used the established role-or-label selector and the same sealed amd64 APK, not a new build. Installed Android 16 verified the exact VPN service, reachable sharing checkbox/downstream control, true system consent dialog and permission denial without starting either owner. Receipt 17293611066. No actual Root-approved traffic, real modem, or physical downstream was exercised.
- [ARM64 test artifact 17293510489](https://github.com/lly8666/wbd-next/actions/runs/50446909829/artifacts/17293510489), `wbd-root-debug.apk`, 8,746,236 bytes, SHA-256 `a45980a268f60ad54d99fc1b81d5725148cfbddf776a98103d80f097638b6e6b`. Both retrieved archive and extracted APK matched recorded SHA-256. Debug qualification signer; separate App ID, not an installation over earlier packages.
- [Scoped evidence](../../evidence/M0/H3074-ANDROID-ENTRY-SCOPED-RESULT.json). Cold cellular application fault remains open; no result is inferred from tunnel Ready or the Android host classifier cases.
