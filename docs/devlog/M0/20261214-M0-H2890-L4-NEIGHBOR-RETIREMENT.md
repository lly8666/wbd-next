# H2890 — shared L4 neighbor resolution and RAW worker retirement

H2888 native Game 8/8 PASS (49236422531, frozen H2884 source); Windows H2888 route comparison 1/4 PASS, original failures retained. Observed WSL eth0 link loss deleted the dynamic next-hop entry. AF_XDP does not run the kernel's usual IP transmit neighbor discovery. Candidate requests kernel resolution through ip neigh use only when the next-hop MAC is absent or failed, retains the existing route event watcher, does not install static Linux neighbor or new product timer or fallback carrier. All modes reobserve temporary L4 RouteUnavailable instead of permanently invalidating the same-scope MTU budget; real interface/MTU bounds remain. Candidate not yet qualified.

Delete old RAW steady worker open/reopen selection, RAW sndbuf A/B, EAGAIN adaptation and socket sampling from the original worker. Explicit probe RAW API remains separately; Win non-XDP independent worker retirement not included. Smoke oracle updated for observed source SACK/PAWS/feedback defaults and actual L4 Stop rather than retired EDT; no change to byte/hash/EOF/UDP/rotation checks. Build and qualification follow in separate workflow commit. No main merge or Recovery default change.

```feature-impact
{"kind":"updated","ids":["linux-raw-tun","dual-rust-tcp"],"reason":"Shared L4 neighbor resolution and retirement of old steady RAW worker selection and tuning; candidate unverified."}
```
