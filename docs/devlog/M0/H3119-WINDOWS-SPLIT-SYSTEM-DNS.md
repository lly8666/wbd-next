# H3119 | Windows: system-configured ordinary DNS for split domains

Base: experiment/m0-win-android-integration-h3085 at e82c606b27533d55545f7cbfefd5c6337f4441c1 (fast-forward of the Android 0.3118 line; Android product 113d50cf852d35413dced13ff119a1f89e25995c).

- Opt in per saved server profile on **DNS → 中国域名直连解析 → 分流域名用系统 DNS**. Old profiles and disabled domain splitting still use the prior settings. Turning off domain splitting remembers the selection.
- Once WBD's previous generation has been restored and before applying the new Wintun, choose the first ordinary IPv4 DNS from Windows' configuration on the selected physical adapter (or the selected host vEthernet) with a route on that adapter. This is the adapter's DNS address, not a second call to the Windows DNS Client through the managed Wintun. It does not import DNS Client DoH/NRPT or IPv6-only resolver policy. If the selected adapter has no eligible IPv4 DNS, the opt-in connection reports that and does not silently switch DNS.
- Only matching DNS queries use this choice. Manually configured `dns.direct` still bootstraps server names. Untouched: tunnel DNS for unmatched names, IP lists and split defaults, dedicated DNS destinations, transport and authentication, the existing Windows network restore transaction.
- Build Go and WinGUI from H3119, reusing the same independently verified unmodified Rust engine and official driver files shipped in H3116. Package and live test results must be attributed to the exact product/runner, not the source-only checks.
- The Android fast-forward carried an Android logging edit in the shared Linux/Android donor. Reconciled its stale assembly blob reference to that exact existing file; no Linux/Android source was edited by H3119.


```feature-impact
{"kind":"updated","ids":["dns-split-ipv6"],"reason":"Document the opt-in ordinary Windows adapter DNS for domains selected by existing DNS split rules; no change to bootstrap, unmatched DNS, or capture and restore policy."}
```

## Live fixture scope

The first hosted run connected but its generic UDP warm-up targeted a private
address which could be classified as direct by the enabled split policy.
Reuse the CI-owned 203.0.113.77/32 TUN alias for the warm-up. Qualify actual
DNS TCP/UDP to the three owned receivers, the unchanged physical DNS, and
both owners' Stop; do not claim the unrelated generic TCP smoke.

The next run verified before/active/after DNS and owned Stop. Use 1200-byte post-Ready UDP on both sides so the common outer-wire audit also covers its existing >1000-byte size threshold. Do not change the product or replace the original package.
