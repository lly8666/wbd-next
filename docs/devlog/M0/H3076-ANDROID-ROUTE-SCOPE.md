# H3076 Android route scope selector

The signed Root APK uses one Connect action. The Apps page chooses all ordinary Apps (default), selected Apps, or the current Android user/profile system VPN preview. The Home summary distinguishes the active owner from the next connection. The profile codec retains the prior `all_apps` setting and package/UID records, including while the explicit system choice is active.

Android consent is only requested for system VPN. That mode reuses the existing Normal/verified-TLS IPv4 TUN path and does not apply Root-App split routing, managed DNS, UID exceptions, sharing or automatic reconnect. Their stored values are not reset. Existing Go/Rust protocol, authentication, FEC, IPv6 business rules and managed DNS code are unchanged.

Qualification: separate 0.3076 test package, Java codec/dispatch controls, one signed stock API36 APK selection/save/reopen and consent grant/deny exercise. Compare real ordinary IPv4 TCP and UDP through the signed APK's VpnService and exact source native program against an owned endpoint. The test launches the native owner using stock guest test adbd, not a mobile Root Manager. No physical/carrier or video result.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Expose the existing Root App and Android system VPN transport as separate persisted route scopes with a common connection action."}
```

## Exact hosted qualification

- Frozen product: `74eb22af402553b49113810e1ca09e32f2995ad4`. [Actions 50466943992](https://github.com/lly8666/wbd-next/actions/runs/50466943992) built and verified signed x86_64 and ARM64 packages and the same-source Linux peer.
- [Android API 36 receipt](https://github.com/lly8666/wbd-next/actions/runs/50466943992/artifacts/17301826800): three exclusive choices, saved/reopened choice, Android consent denial with no owner, and real approval. The signed APK's VPN service carried an independent ordinary app's unbound IPv4 TCP (65,573/131,101 bytes with matching hashes and EOF) and four UDP replies. Owned TUNs were removed on Stop. The native owner was launched by the stock guest fixture; a phone Root Manager, carrier, and video playback were not tested.
- [ARM64 test package](https://github.com/lly8666/wbd-next/actions/runs/50466943992/artifacts/17301087580): `org.wbdnext.rootclient.h3076qual`, v0.3076, APK SHA256 `07645484cb462e10509b9bda5f2699ec14bef52498c06757123791d0383e433f`. Qualification signature, not a production upgrade signer.
