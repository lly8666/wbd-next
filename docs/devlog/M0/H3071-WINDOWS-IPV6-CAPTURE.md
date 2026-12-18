# H3071 Windows owned IPv6 application capture

The old Windows transaction captured only IPv4. Managed DNS already returns AAAA NODATA in the covered path, but literal/cached IPv6 and ordinary OS connections could still use the physical IPv6 default route. Keep the project NO-WFP contract: install the exact two IPv6 /1 capture rows only on the owned Wintun while the authenticated session is applied. Wintun native owners already discard unsupported inner IPv6. Reuse the existing route sidecar, Stop/CAS and crash recovery. No physical route exception, DNS/IPv6 global setting or external wire change.

Outer IPv6 remains the original WinXDP physical transport. If the ordinary OS lookup now selects the Wintun capture, compare constrained real physical routes excluding the owned tunnel. The watcher retains route/source/NDP and physical MTU inputs. App sockets do not receive an IPv6 bypass to the outer server. Bootstrap AAAA remains independent. This is default-route capture, not a claim against existing more-specific LAN/static routes, apps bound to physical NICs or unmanaged network namespaces.

Validate exact Windows/Linux WSL Normal IPv4, Normal IPv6 literal and Auto IPv6 AAAA bootstrap. The owned IPv6-only private peer has real TCP+UDP positives before and after, no peer app data while connected, actual /1 readback on the owned Wintun, and intact original outer traffic and Stop within the same run. Product proof pending.
```feature-impact
{"kind":"updated","ids":["dns-split-ipv6"],"reason":"Add Windows connected-only native IPv6 default-route capture with owned Stop and independent physical WinXDP IPv6 transport; never recreate legacy WFP or suppress bootstrap AAAA."}
```
