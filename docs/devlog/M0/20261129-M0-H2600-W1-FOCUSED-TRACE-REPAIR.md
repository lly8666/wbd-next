# H2600 focused experiment first acceptance and concrete correction

7948a69 exact Windows 381/381 + release and both governance PASS. Linux x86/ARM both compile FAIL E0061/E0023: two Game callers of MiddleTcp missed by prior source change; Q0 not run. W1 Windows 1% 40s real FAIL 0.247734 Mbps, 2,147,337/2,344,064 bytes, no EOF. Frozen Linux comparator did not run because route-key on DrvFS failed owner-only regular-file check; fix location, not security validation. Raw W1 ZIP 15317929158 independently CRC/SHA checked.

Primary flow port53439→5400: 759 ACK emit/actual submit pairs by (seq,ack) FIFO on one Windows clock. Emit→submit P50 1.296ms P95 9.249ms P99 11.353ms max13.392ms; submit→return P50 0.185ms max2.011ms; total ACK accepted 763/763; server ingress offered783 full0. Server main SRTT starts407ms, rises~1.89s and pacing collapses from75MB/s initial to108602B/s by sample10, 24535B/s by sample39; windows open, source pending131072B. Twelve sampled M4→first cumulative ACK covering data range 0.72–4.354s (includes loss/reordering/recovery, not per-packet RTT). This rules out a sustained seconds-long local ACK submission queue in this sample; cannot rule out carrier scheduling, ACK generation semantics or sender rate sampling. Frozen Linux comparator still required. See docs/evidence/M0/20261129-H2600-W1-FOCUSED-TRACE-FIRST-RESULT.json.

Repair exactly Game constructor/pattern to carry None/ignore timestamp, leave Game behavior intact. Move Linux comparator secret and installation state to real /tmp owner-only directory and clean it, add existing Linux ready fq for comparator as used by qualified native tests. Validate script syntax before VM setup; candidate download fails early on actual x86 build failure. Rerun two focused lanes in parallel, not broad matrix; retain H2599 candidate arbitration unchanged, all outer protocol invariants unchanged.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Complete two Game call sites for sampled Normal ingress timestamp without changing Game behavior; repair frozen Linux reference fixture owner-only path; focused results pending."}
```
