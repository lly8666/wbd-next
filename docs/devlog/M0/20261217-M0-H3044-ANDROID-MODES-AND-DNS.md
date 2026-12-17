# H3044: Android Root normal/Game handoff, network and DNS defaults

Reference product H3043 `7d17adecd`; existing stock Normal-off control
[50073668058](https://github.com/lly8666/wbd-next/actions/runs/50073668058)
only qualified IPv4 Normal off. The latest Android 16 evidence proves an
ordinary session reached UID routing and native ownership, and a Game group
completed lane cold admissions and native loop start then stopped at
DATA_HANDOFF before UID routing. No private phone diagnostics are stored here.

Restore the historical `1a681f159` Android-only dedicated receiver contract
also for Game2/4: each normal or Game original Go cold receiver is private
to one authenticated association, not a shared Ethernet listener. After
actual Go detach and a separately active Rust receiver, retire that individual
Go receive socket. The shared Linux/IPv6 tuple gate, original final ACK and
native Stop semantics remain unchanged. The new dedicated lane from a real
hot replace uses the same existing owner boundary; no feature enables lane
rotation here.

A phone reporting that Normal FEC is connected does not by itself demonstrate
FEC, data, or DNS. Keep ordinary literal IPv4 application TCP/UDP evidence
separate from selected Android resolver evidence, compare Off/Fixed/Auto on
same source, and exercise Game2/4 both supported FEC states before release.
Use private stock Android/Linux L4 fixtures only. Default outer cap and the
TUN-effective MTU are distinct; the Android app now defaults to 1350, with explicit
saved values preserved. Prefer eligible Wi-Fi, otherwise IPv4 cellular.
Preserve system and Private DNS settings; do not claim ordinary UID routes
capture the whole-device resolver or silently change resolver policy.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Restore scoped Android IPv4 receive-owner handoff for Game and qualify connected app DNS, transport modes and user-facing Android network defaults with separate evidence."}
```

## First exact seven-mode result

`67b043c52` run 50079300908 finished 7/7 jobs (3 builds and 4 real
stock business groups). All seven Android IPv4 profiles passed real
ordinary UID TCP/UDP/near-MTU payload and owned Stop against one matching
Linux server build in default shared/L4 per controlled job. This is actual
Normal Off, Fixed1 and Auto, Game2/4 Off and Fixed1, not a claim about every
FEC preset or a loss/recovery benchmark. Android cap 1350 was explicit
for this first run; Linux default is unchanged. Effective inner MTU was
1279 for Normal Off, 1265 for Normal FEC, 1263 for Game Off and 1248 for
Game fixed. Group startup witnessed 2/4 independent old IPv4 Go receive
retirements, not just a connected label. Exact signed stock x86 APK
Save/reopen passed. DNS route and new default GUI checks continue on the
new, separately recorded source.
