# M0 H3051 — Android platform AAAA-only startup on the selected network

- Extends H3050: ordinary IPv6 literal, explicit DNS AAAA/native CLI, protected IPv4, same-resolver DNS/HTTPS and Stop all passed stock controls (50219404330) on `c5691a9caaf95270d19d18a3e9e5ac709167a79b`. The original physical handset event was before Root and had no target type proof.
- Exact stock Java diagnostic run 50219493950 showed a real owned IPv6 source but no platform IPv6 default route. The standard selected-Network hostname lookup sent zero AAAA and returned no address for the test AAAA-only name; the same selected Network with Android platform explicit AAAA sent a real query and returned the exact address. Preserve that expected red baseline; fixture 50219025475 also distinguished passing v4/v6 literals and hostname A.
- Minimal behavior change: existing generic lookup and A preference remain. If no eligible peer was returned and the live chosen network has an eligible native IPv6 source (not CLAT or IPv4-only), request a typed AAAA via Android platform on that same Network, using system resolver options. The wait is bounded; no new upstream, no trust/Private DNS changes, no application DNS routing or IPv6 user egress change. API28 retains prior behavior. Scope is server hostname startup only.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Typed AAAA retry for server startup on an already selected native IPv6 network; no change to ordinary application DNS, authenticated carrier or desktop."}
```
