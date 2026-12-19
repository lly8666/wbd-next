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
