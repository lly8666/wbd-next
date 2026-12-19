# Android application IPv6 route eligibility

Root application mode only. Isolated stock AOSP 36 guest, two ordinary application UIDs on one dual-stack Wi-Fi Network. Use a lab dual-stack DNS authority returning both families under fresh names. Compare the visible link, default and selected-Network lookups and UDP connect without payload, before, during and after one UID-specific unreachable route. No device VPN, global IPv6 toggle, external service, phone or product changes. An unreachable socket is not proof that the framework hides IPv6 or the app retries IPv4.

```feature-impact
{"kind":"none","ids":[],"reason":"Isolated stock guest route and resolver comparison plus prior exact result record. No product change."}
```

50493644639 stopped in TAP IPv6 neighbour preflight, before application probes. Keep the original proven IPv6 router advertisement and add DHCPv4 DNS to the same private authority. Require bidirectional neighbours.

50493889257 proved ENETUNREACH for one selected UID only, same Wi-Fi IPv6 address still visible and clean removal. All four system lookups were IPv4 even before insertion, so this did not establish a family change. Follow up with isolated global-unicast route availability, dual answers required in controls and a late filter comparison. No forwarding beyond the isolated TAP.
