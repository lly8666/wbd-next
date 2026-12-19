# Android application IPv6 route eligibility

Root application mode only. Isolated stock AOSP 36 guest, two ordinary application UIDs on one dual-stack Wi-Fi Network. Use a lab dual-stack DNS authority returning both families under fresh names. Compare the visible link, default and selected-Network lookups and UDP connect without payload, before, during and after one UID-specific unreachable route. No device VPN, global IPv6 toggle, external service, phone or product changes. An unreachable socket is not proof that the framework hides IPv6 or the app retries IPv4.

```feature-impact
{"kind":"none","ids":[],"reason":"Isolated stock guest route and resolver comparison plus prior exact result record. No product change."}
```

50493644639 stopped in TAP IPv6 neighbour preflight, before application probes. Keep the original proven IPv6 router advertisement and add DHCPv4 DNS to the same private authority. Require bidirectional neighbours.

50493889257 proved ENETUNREACH for one selected UID only, same Wi-Fi IPv6 address still visible and clean removal. All four system lookups were IPv4 even before insertion, so this did not establish a family change. Follow up with isolated global-unicast route availability, dual answers required in controls and a late filter comparison. No forwarding beyond the isolated TAP.

## Result and recommended integration

[Action 50494173887](https://github.com/lly8666/wbd-next/actions/runs/50494173887/job/155803188348) on 228a0863635a03c6a3ce6296658c891fe3d5ff7e passed the Android 16 guest control. [Receipt 17311738707](https://github.com/lly8666/wbd-next/actions/runs/50494173887/artifacts/17311738707), ZIP SHA256 2613309fdc0d4f7baff9e529dfbbadb832dccff079efc64f7d67397c47c6acf6. The private topology has a global-unicast source-selection route without an outside gateway. Five observed rows in order, fresh lab names on one default Wi-Fi Network, both address families offered. UDP connect is a route check without sending a payload.

| App and condition | IPv6 address visible | IPv4 connect | IPv6 connect | Default DNS | Network-bound DNS |
|---|---|---|---|---|---|
| Selected, baseline | yes | OK | OK | 4,6 | 4,6 |
| Selected, OUTPUT reject alone | yes | OK | OK | 4,6 | 4,6 |
| Selected, early UID unreachable alone | yes | OK | ENETUNREACH | 4 | 4 |
| Excluded, same time | yes | OK | OK | 4,6 | 4,6 |
| Selected, after removal | yes | OK | OK | 4,6 | 4,6 |

The existing late filter can reject packets after a socket source check succeeds. Android's [resolver](https://android.googlesource.com/platform/packages/modules/DnsResolver/+/refs/heads/main/getaddrinfo.cpp) uses the app UID and mark when testing connectivity under AI_ADDRCONFIG. The change in returned families matters even though the baseline already preferred IPv4.

For the Root app path, prefer early IPv6 unreachability for protected app UIDs and preserve the existing egress reject for already-open sockets. No global IPv6 changes or VPN service. Keep the server's selected physical Network, root carrier, other UIDs, and local loopback intact. Do not copy the single test rule verbatim into production. Account for the selected Network's IPv6 DNS transport before blocking routes, particularly when it has no IPv4 resolver. A route miss before OUTPUT can prevent even a local DNS redirect. Never grant arbitrary external IPv6 to make DNS work. Verify the exact UID scope, journal ownership, activation after authenticated readiness, Stop/crash cleanup, rollback and NetID changes. Do not disable Private DNS or flush device caches.

Scope is a platform experiment. This did not change the installed client or prove an IPv6 outer connection concurrently. Next acceptance must combine the guards with the real Root owner, IPv6 server, protected IPv4 app bytes, zero external IPv6 app packets, excluded UID and successful Stop. Compare cold starts on physical dual-stack Wi-Fi and cellular, including a sole IPv6 resolver, before attributing YouTube. Retained playback, custom encrypted resolution, address literals and cached answers are independent cases.
