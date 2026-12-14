# H2859 — H2857 acceptance and default selection

User requests rapid acceptance and default decisions including L4. H2857 run49185188225 completed all 6 jobs, 24/24 reported exact TCP300 GE0, no >=5s gap, no independent ZIP audit. Evidence docs/evidence/M0/20261214-H2857-WIN-OWNER-RESULT.json. Normal up W1 7763 -4.5% throughput/-4.5% CPU/GiB; W1Q 9V74 +1.2%/-8.6%; pin 7763 -4.5%/-4.0%. Fixed down W1 7763 +15.9%/-13.5%; W1Q 7763 +11.5%/-10.9%; pin 9V74 +11.0%/-11.8%. W1 Normal 1s gaps rise14->34; pin 8->10; no all-CPU claim. Reported core masks [3,12], actual TX/RX pin [1,4], guest topology not host physical proof. Historical Normal weak/mixed W1Q regressions still relevant.

Select W1Q candidate default on experimental branch for WinXDP Normal/Fixed only, not promotion to main. Existing explicit dual/w1/w1q maintained. Auto/Game and non-WinXDP unchanged. W1, hard pin, Recovery, Head Repair, split, L7 default OFF. H2853 and outer range work retained. No new production flag, queue, timer or controller.

L4 positive native GE0 both ISAs and historical workload evidence: choose explicit single-peer research path, but do NOT enable globally today. ScopedRawIpv4Tx::open uses process env WBD_M0_ARCH_XSK_NEXT_HOP and WBD_M0_ARCH_XSK_PEER, XskTx binds queue0 and submit rejects dest!=peer. Cannot represent multi-client service, route/neighbor ownership or arbitrary physical egress without cold per-owner binding. RAW/train8 generic default. Not a performance rejection or demand for defensive fallback. Necessary construction: actual per-owner egress/next-hop identity with physical support and qdisc semantics, no fabricated MAC/global peer/auto fallback.

Targeted verification: new Windows build actual unset W1Q vs explicit dual on Normal down GE0 and Fixed up/down GE20; Linux same frozen H2853 GE20 carrier RAW/train8 vs L4/EDT0 x86 down/ARM up with Recovery OFF. Same-host paired, source/hash and business/Stop, no CPU filter. Historical maintenance failure retained. Mixed and Auto/Game not newly qualified.

```feature-impact
{"kind":"none","ids":[],"reason":"H2857 evidence acceptance and decision record; actual product change follows separately."}
```
