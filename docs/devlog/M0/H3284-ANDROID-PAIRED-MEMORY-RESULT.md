# H3284 Android paired idle-reclaim qualification (2026-12-26 UTC)

## Source and scope

Candidate **5df8f4743b7e2fdcb7dcea145cb7db7d019d3632**, native build [51933601711](https://github.com/lly8666/wbd-next/actions/runs/51933601711), Android x64 artifact 17906067858. Baseline native source **5715585dd3c9738f6aac12fa77f8e6893c3c3043**, build 51924040223; its original product input trees are identical to central H3282 01e342643a977b1f77404994044e3cba8abd5f47. Both arms use the same frozen baseline Linux x64 server (not a candidate Linux comparison). Source trees, SHA256 and ELF/manifest guards passed.

Fixture-only commit 0d56337fc999c576780b3e41cf2384e166bc2342, Action [51933927995](https://github.com/lly8666/wbd-next/actions/runs/51933927995), 3/3 jobs passed. Off and Game baseline then candidate; Normal Fixed reversed order. AOSP16 root native CLI plus real ordinary foreground Android App data. Each arm same native PID/lease/connection across 3 x 20s two-TCP down+UDP+ping pressure, 60/60/120s live cooldown. PID identity and unset selector, CPU/packet receipts, full Stop exact. Not the product GUI process or physical handset.

Artifacts: Off 17907157908; Normal Fixed6 17906673668; Game4 Fixed6 17907585389.

## Resident memory (MiB)

Client columns RSS/PSS/Private Dirty/Anonymous. Connected baseline and cooldown are median of samples in last 5s; load peaks are independent maxima. No sample errors. Third final cold 120s, checkpoint 60s retained.

| Mode/arm | baseline | peak1 | cold1 | peak2 | cold2 | peak3 | cold3 (120s) |
|---|---|---|---|---|---|---|---|
| Off old |59.16/32.51/28.50/16.53|75.04/47.97/36.26/32.28|74.68/47.98/31.91/31.91|75.66/48.64/32.48/32.90|75.34/48.63/32.15/32.57|75.75/48.71/32.56/32.98|75.46/48.76/30.96/32.70|
| Off new |59.55/32.75/28.77/16.70|74.30/47.07/37.05/31.39|73.30/46.45/30.39/30.39|75.88/48.92/32.69/32.91|75.78/48.92/32.59/32.80|76.06/48.92/32.87/33.09|75.65/48.79/30.94/32.68|
| Fixed6 old |59.47/32.89/28.86/17.04|72.21/45.13/37.24/29.72|71.76/45.13/29.27/29.27|73.08/45.91/30.00/30.59|72.55/45.92/29.35/30.06|73.71/46.39/30.52/31.23|72.02/45.38/27.80/29.53|
| Fixed6 new |59.15/33.00/29.07/17.04|71.91/45.02/37.56/29.73|68.28/42.07/26.10/26.10|73.54/46.64/30.61/31.36|71.80/45.59/28.81/29.55|73.60/46.72/30.61/31.36|72.43/46.23/28.18/30.19|
| Game4 Fixed6 old |84.42/57.82/53.70/42.14|88.70/61.47/57.04/46.36|88.13/61.48/45.79/45.79|89.27/61.97/46.87/46.87|88.62/61.97/46.22/46.22|89.43/62.69/47.02/47.02|89.41/62.76/45.20/47.00|
| Game4 Fixed6 new |84.98/58.56/54.57/42.68|89.54/62.38/58.02/47.12|87.14/60.67/44.72/44.72|90.28/63.14/47.86/47.86|88.02/61.54/45.60/45.60|90.27/63.60/47.85/47.85|90.17/63.69/45.81/47.75|

Scudo primary+secondary PSS baseline, final idle1/2/3: Off old 6.34,21.72/22.11/22.18 vs new 6.39,20.07/22.20/22.01. Fixed old6.48,18.66/19.16/18.57 vs new6.45,15.45/18.61/19.19. Game old29.68,33.24/33.56/34.28 vs new29.64,31.61/32.34/34.39. Third 60s and 120s memory almost identical; no claim that returning allocator pages solves sustained retention.

Candidate each mode only **one connected-idle** call in first cold period: Off 31744->31116 KiB (628 KiB, 70us); Fixed 29284->26720 (2564 KiB,179us); Game 46920->45792 (1128 KiB,150us). result=1, active_owners=1, busy_owners=0; original policy 25s quiet/5s tick, floor24576 KiB, delta16384 KiB. Baseline zero calls. No last-retire calls observed before process exited. FEC idle true Stop receipts: Normal Fixed6 retired_blocks=280 reclaimed_bytes=4728416 remaining_active=0 remaining_bytes=0; Game4 retired_blocks=62 reclaimed_bytes=579854 remaining_active=0 remaining_bytes=0. Off none as expected.

## Business and CPU

18/18 TCP legs exact hashes/EOF, full native Stop exit zero and TUN cleanup; all pressure traffic on original app route, not proxy-only fake payload.

| Mode | mean TCP formal Mbps old->new | native client ticks/GiB old->new | UDP down missing per 3000 old->new | ping received/60 old->new |
|---|---|---|---|---|
| Off |170.06->172.44|3537->3402|146->215|59->56|
| Fixed6 |83.83->85.62|6457->6312|51->81|60->58|
| Game4 Fixed6 |26.55->26.69|25902->27131|28->38|60->60|

Every arm guest CPU1 sustained >=95% in 18-23 of 25-26 one-second intervals. Host core saturation also occurs (Game especially). Do not infer meaningful general performance improvement or regression from these small limited AVD differences. Ordinary traffic App Java heap is not product native RSS. The full artifact preserves per-core raw CPU, App/native dumpsys, VMA summaries, TCP/UDP/hash/Ping and side receipts.

## Selection

**Reject selecting this Android allocator policy as an effective retention fix** despite successful primitive/actual release. By third 120s cool PSS Off +0.03 MiB, Fixed +0.85 MiB, Game +0.93 MiB vs same-host old baseline. First idle has small relief, not sustained. FEC retirement evidence is independent and remains positive. No claim of leak absence. One follow-up API>=34 M_PURGE_ALL with true new pressure epoch, Android-only, to decide whether meaningful physical return is possible; no Linux/Windows rebuild.
