# H3191: bounded sparse Elastic ingress protection

Exact native H3188 source 8701114c606de607aeb6c504f3cc6522d35418ad build 51753757606. Four independent Actions 51754287361 (Xeon8573C), 51754287496 (N2), 51754307091 (Xeon6975P-C), 51754306826 (N2). 36/36 qualified workload legs, 288 TCP exact hash+EOF, actual UDP offered 1302.1 or 39062.2–39062.5pps with zero app receiver socket drop. Artifact ZIP SHA256/CRC verified. No default promotion.

## 32 extra exclusive Elastic seats — practical candidate
Uncapped GE20 down 8 TCP + 2Mbps UDP/192B: baseline UDP median37.8005%, extra32 median0.4352% (4/4 original33.10–39.99% to0.158–0.988%). Local UDP admission refusal 69242→695, eviction165→0. TCP same-run +0.71,+4.75,+0.84,+6.44% (median +2.79%); server CPU/GiB all4 improve, median -1.83%; UDP p99 median +6.65ms (2.12–13.33ms). Original shared 1024 slots/credit unchanged, actual base Middle peak remains full and new total peak1048; no root cause claim for ACK queue itself.

Capped aggregate160Mbps + 2Mbps UDP: UDP median1.568→0.160%, local refusal2503→2, eviction49→0, TCP paired median -0.03%, UDP p99 +0.78ms, CPU/GiB -0.24% median (one N2 +5.54%, retained). 64 slots uncapped UDP median0.192%, refusal131; one TCP -2.14%, p99 +13.94ms median. Prefer32 for balance, not more buffering than needed.

High PPS same cap160 + actual 60Mbps UDP/192B: baseline median UDP63.11%, extra32 same median (paired +0.00027pp), TCP +0.66% median, UDP p99 +7.84ms median. Local refusals 2941321→2944994, eviction519813→512238. Extra64 not consistent, p99 +12.45ms. This is genuine excess offered load (no app/socket artifact), not fixed by a few reserve slots; backend capacity remains limited. TCP/UDP application offered rate and CPU/receiver qualification are separately recorded.

Extra32 only for original Linux Normal server Elastic (unprocessed UDP) with same shared work discipline, no extra TCP admission slots or service quantum, bounded additional 32 packets/session. Typical 1460B payload allocation budget order 47kB plus bookkeeping, worst-case 64KiB jumbo up to ~2MiB if all extra slots carry jumbo. No claim of physical mobile/Windows/Internet validation. Opt-in `WBD_H3188_ELASTIC_RESERVE=32` only; retain 0 default on branch. Continue driver publication and child fence work for actual consumption.
