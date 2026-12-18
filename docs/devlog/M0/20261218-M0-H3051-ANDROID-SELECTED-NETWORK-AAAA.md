# M0 H3051 — Android platform AAAA-only startup on the selected network

- Extends H3050: ordinary IPv6 literal, explicit DNS AAAA/native CLI, protected IPv4, same-resolver DNS/HTTPS and Stop all passed stock controls (50219404330) on `c5691a9caaf95270d19d18a3e9e5ac709167a79b`. The original physical handset event was before Root and had no target type proof.
- Exact stock Java diagnostic run 50219493950 showed a real owned IPv6 source but no platform IPv6 default route. The standard selected-Network hostname lookup sent zero AAAA and returned no address for the test AAAA-only name; the same selected Network with Android platform explicit AAAA sent a real query and returned the exact address. Preserve that expected red baseline; fixture 50219025475 also distinguished passing v4/v6 literals and hostname A.
- Minimal behavior change: existing generic lookup and A preference remain. If no eligible peer was returned and the live chosen network has an eligible native IPv6 source (not CLAT or IPv4-only), request a typed AAAA via Android platform on that same Network, using system resolver options. The wait is bounded; no new upstream, no trust/Private DNS changes, no application DNS routing or IPv6 user egress change. API28 retains prior behavior. Scope is server hostname startup only.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Typed AAAA retry for server startup on an already selected native IPv6 network; no change to ordinary application DNS, authenticated carrier or desktop."}
```

## Acceptance

- Run 50220055288 exact stock Java: absent IPv6 default route remained, exact server AAAA query and response observed, IPv4 A precedence and IPv4-only rejection preserved, both literal families passed. Ordinary UID, no Root request.
- Native run 50220428942 private stock Android and Linux L4 exact source: four arms accepted literal IPv6, explicit AAAA, IPv4 outer, and independent ordinary A/HTTPS. Protected IPv6 TCP/UDP yielded zero private-origin packets while active; excluded and Stop controls preserved. Java and native qualification are distinct.
- Exact co-installable ARM64 APK artifact 17192193287 was independently v3 verified; no handset root authorization was attempted.

## Prior feature card row retained (H3047)

```json
{
  "platform": "Stock Android 15/16 x86_64 / exact Linux L4",
  "scope": "H3047 System, Direct, domain split and custom Tunnel Off/Fixed6/Auto. A/AAAA/CNAME, tunnel size/timeout retry, hostname HTTP, TCP/UDP and Stop. Signed manual-DNS Save/reopen and coexist.",
  "status": "FUNCTIONAL_PASS",
  "source_sha": "82cdbfe83d643d59a9da635aee25fdaca13391fc",
  "evidence": "docs/evidence/M0/20261218-H3047-ANDROID-MANAGED-DNS-QUALIFICATION.json"
}
```
