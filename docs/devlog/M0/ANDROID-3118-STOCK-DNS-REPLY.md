# Android 0.3118: stock hotspot IPv4 DNS replies

The exact H3117 candidate reproduced a lost first IPv4 UDP reply after managed DNS started. The same downstream gateway and resolver worked before Start and after Stop. While active the request left Android and the authority's reply entered raw PREROUTING, but did not reach INPUT. This also occurred with default source-path settings and was not the strict rp_filter counter. A controlled before/after/removal replay in Actions 50999827444 restored the first UDP and UDP/TCP A and AAAA only while the exact reverse lookup was present.

For the same verified Android physical Network, add only the synthetic unmarked IPv4 reverse lookup (local source, system DNS server, UDP/TCP destination 53 and the physical table). This is not output authorization. The existing UID/mark DNS guards, managed downstream DNS, IPv6 forwarding guards and connection/authentication remain unchanged. The system's currently reported stock resolver or the selected Network's DNS snapshot can qualify the rule. No guessed fallback is installed for an unknown or different upstream Network. Session cleanup restores the exact original state; old journals do not claim the new rows.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Keep stock IPv4 hotspot DNS replies routed on their verified Android Network without widening DNS output access."}
```
