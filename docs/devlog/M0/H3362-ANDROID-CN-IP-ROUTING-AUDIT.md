# H3362 — Android existing China IPv4 data routing audit

2026-12-31. User clarified that DNS QNAME determines resolver egress and **the resolved destination IPv4 determines ordinary data egress by design**. This is an audit of existing IP-based routing, not an implementation of advanced domain-to-data routing. No FakeIP, IP learning or DNS product behavior changes.

## Source and route audit

Latest product branch `95dafa93024d5b11b5cfa5124cbbbe053757f68b`. The last delivered Android package's exact validated source `06e93cd48dcad3b988f10cdafeca62bc73331cac` from H3359 is used in actual tests. The UI Activity/Service/settings/NativePayload, actual CN file, Go root direct/route, single/group/all-app journals, system TUN and tether route implementation have identical Git blob identities in both versions (file-level proof archived). H3361's shared TCP history fix does not change Android route selection.

- GUI passes `cn_ip_direct` only for Root split-routing with the explicit China IPv4 checkbox. Selecting China DNS alone does not enable this independent setting. Service propagates `--android-cn-ipv4-file` through actual launch/reconnect; packaged hash verified before stage. No missing boolean or valid CIDR drop found.
- `android_root_direct_android.go`, `rootjournal/direct.go`: parse canonical snapshot, merge up to16 manual prefixes, remove duplicate and exact peer /32 (independent existing peer exception), fail explicitly on invalid input; all 5500 current prefixes valid/nonoverlapping.
- `rootjournal/{journal,group,allapps}.go` private table19842 default TUN + more-specific `throw CIDR`. Full direct FIB and exact peer exception verified before publishing UID selector(s) at priority9600. Stock later netd rules provide normal direct egress; this is not a forced choice of a particular physical interface.
- Root system-default TUN uses distinct priority21990 rule with fwmark0/0x30000 and iif lo, so deliberately preserves explicit/protected network selection. `throw` still removes CN traffic from WBD's TUN. Managed ordinary DNS policies are separate TCP/UDP53 dispatch, not business routing. System VPN preview not the same as Root system TUN. Selected UID/group/all-app/tether adapters share the same direct-prefix implementation; this test does not claim physical handset, carrier, USB/hotspot forwarding or every network-bound App.
- Prior H3045 [50096853766](https://github.com/lly8666/wbd-next/actions/runs/50096853766) proved synthetic /31 matched and neighboring actual TCP+UDP, and installed the whole authentic 5500 APNIC table, but never exercised business to a table-member public IPv4 alias. H3148 [51526622834](https://github.com/lly8666/wbd-next/actions/runs/51526622834) tested managed DNS and downstream scope. This audit adds the missing exact active table-member actual data receipt.

## Current official IP data comparison (read only)

Android bundled APNIC CN snapshot 2026-11-16, 5500 merged CIDRs, 342,941,440 addresses, original exact SHA256 `3c2f048e0d70bda194f4b0b066ba4a82ba42cb4b2415ad1e7ef85060a0a7413b`. Domain-rule manual update does not update the IP file.

Verified official [APNIC 2026-12-31 delegated file](https://ftp.apnic.net/stats/apnic/delegated-apnic-20261231) against its published MD5, recomputed canonical disjoint coverage: 5497 collapsed CIDRs, 342,940,160 addresses. Added one /23 (512 IPs, `141.229.84.0/23`) not covered by packaged table, 1792 previously covered IPs no longer registered CN in this APNIC file. Current [RIPE NCC NRO combined delegated data](https://ftp.ripe.net/pub/stats/ripencc/nro-stats/latest/) 2026-12-30 verified its published SHA256: besides APNIC CN, ARIN one /24 (256) and RIPE18 registrations (44,544) CN, all absent from bundled old APNIC-only table. Combined 45,312 current registered CN addresses missing (~0.0132% of old table). Registry country not actual endpoint physical geolocation; do not blindly reinterpret all non-APNIC allocations or overseas CDN as domestic geolocation. The user gave no actual destination to compare. Data audit evidence includes exact hashes and difference lists. No data/logic changes selected in this investigation.

## Actual qualification (signed H3359 source, stock API36 isolated private Wi-Fi)

[52953421852](https://github.com/lly8666/wbd-next/actions/runs/52953421852) strict PASS selected ordinary app UID and all ordinary apps, with full same APK 5500 FIB exact readback, exact routes and Stop. [52954913945](https://github.com/lly8666/wbd-next/actions/runs/52954913945) strict PASS separately tested Root system-default TUN, actual 21990 rule and two IPv6 guard rules, default/explicit fwmark route readback and real ordinary-App business. All use three privately assigned *numeric aliases* reachable only inside the isolated runner; no public IP probe or account. Source package hash and APK asset hash checked. Both the app source IP and socket peer at the private origin were verified with bidirectional exact payloads: 4 UDP datagrams (near-MTU included), TCP 65,573B up and 131,101B down + EOF per actual destination.

| Destination / membership | Selected App | All Apps | Root system-default TUN |
|---|---|---|---|
| 223.5.5.5 (table member) | Physical | Physical | Physical |
| 114.114.114.114 (table member) | Physical | Physical | Physical |
| 9.9.9.9 (not in table) | TUN | TUN | TUN |

9/9 real TCP business pairs and 36/36 UDP datagrams in actual active tests. Each of 3 cycles after Stop restores the selected physical routing and proves ordinary post-stop physical echo. System default uid0 kernel route-get for default network mark: both members wlan0 and nonmember wbdc0. Explicit selected physical mark route-get: all3 wlan0 by design, not actual bound-app-socket qualification. Exact kernel rule and source evidence archived. Raw artifacts 18325640752 and 18326395648. First system-only run 52954239008 stopped due fixture's inappropriate UID parser matching deliberate system rule; second 52954288113 failed before route establishment due generated fixture certificate notBefore 1s ahead of emulator clock. Corrected only the fixture guard/readback and certificate settle; definitive system run above strict PASS.

**Judgment:** did not reproduce an IP already present in active CN FIB taking WBD tunnel on the three actual stock Root scopes. No app field trace or physical vendor phone/cellular test; direct fallback relies on later Android route policies. Remaining real issue from audit is limited outdated/registration-only coverage, and ambiguity of actual target IP for reported apps. Need actual numeric destination, runtime `V4_PUBLIC_ANDROID_CN_IPV4_DIRECT_APPLIED`, effective `ip -4 route get <IPv4> uid <App UID>` with actual socket mark where relevant, or real path captures if matched in table yet tunneled. No product source modified.

```feature-impact
{"kind":"updated","ids":["dns-split-ipv6"],"reason":"Read-only audit and new actual Android Root full packaged country IPv4 data-egress verification in selected, all-app and system-default scopes; document official address coverage differences and field limits without changing product routing."}
```
