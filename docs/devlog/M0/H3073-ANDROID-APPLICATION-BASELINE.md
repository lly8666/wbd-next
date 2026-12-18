# H3073 Android application path baseline

Product source: H3053 `c1afe13ccd00db8f6c41ab818d98a854dad81686`. No product changes in the comparison.

- [Stock Android UDP/443 fixture](https://github.com/lly8666/wbd-next/actions/runs/50328185260), harness `061d3f0e98a9d72f793c4595fcfc33b2322272ec`: private known-payload UDP/443 is an observation of transport only, not a QUIC test. Compare exact TCP and observed lifecycle on the same laboratory path.
- [Stock Android managed DNS and HTTPS](https://github.com/lly8666/wbd-next/actions/runs/50328309352), harness `68c791ab4babc7bf7cb293f7c9b06082f75ea9cd`: private authoritative A/AAAA, same-endpoint TCP and owned HTTPS. Does not touch third-party services, Private DNS configuration or the handset.
- Separate follow-up: consent-based VpnService integration. Present Android port has no JNI implementation for WbdVpnService NativeOwner. Existing Root transport needs its already-authorized AF_PACKET/raw sockets; the product opens and configures its own TUN today. Do not relax the Root UID boundaries in lieu of a VPN handoff.

Status: tests started; production fault and full-device mode are unverified. Root mode unchanged.
