# H3353 — Native FEC4–6 short-group repair default and WinXDP long-stagger capacity

2026-12-30. Selected exact product source `cbbb4c014f40f2dc91f38abc1ca028f07653a37d` on the experimental integration branch, based on H3352 `9b3be3dffe10202e9aed3eee5effddf87b8bc708`. User-directed native cross-platform default; main unchanged.

```feature-impact
{"kind":"updated","ids":["fec-fixed","game-fixed-fec"],"reason":"H3353 extends selected Fixed4–6 P2 short repair to Windows and Android native Normal/Game owners, preserves Linux L4/RAW, and selects WinXDP Game4 mode2 cache8192 with real physical receipts."}
```

## Product contract

- Linux routed L4 and real RAW, Windows WinXDP and WinDivert, Android RAW native client, Linux server, both traffic directions: **Normal/Game2/Game4 Fixed4,5,6, P2 only** use one shared short-group selector. Explicit 0 rollback: `WBD_H3341_SHORT_REPAIR=0` (Normal), `WBD_H3342_GAME_SHORT_REPAIR=0` (Game). Off, Fixed0–3, Auto, P0/P1 remain unenhanced.
- Existing grade original correction counts, block-close time, base row deadline, lane schedule, original repairs, crypto and state machine remain unchanged. H3345 target is max(original r, min(k*mult, grade redundancy(cutoff+1))) when k<=cutoff; otherwise original r. Normal cutoff12/mult5, caps F4/5/6=10/13/17; Game2 cutoff8/mult4, caps7/9/12; Game4 cutoff4/mult3, caps4/5/7. Extra optional copies repeat legitimate encoded rows with fresh outer PN/AEAD and ordinary receiver dedup. Shared bounded128 tail, due14–32ms after closure, expire34ms; Game4 optional physical guard256. No additional primary row, forcing full groups, thread, wire format, expiry extension, or primary eviction.
- Windows Normal returns base vs optional parity tags in private batching only; ordinary type3 wire, no outer phase changes. Native positive actual M4 prefix commits count base and optional separately, never a rejected prefix. Windows Game actual positive per-lane receipt hooks shared with native Linux/Android, distinct original/optional counters; diagnostic class histogram and lane audit remain cold/opt-in except stop receipts.
- Game4 mode2 long-stagger lane cache default 8192 for Linux (unchanged) and WinXDP, all Off/Fixed0–6; actual backend-specific cold selection, existing explicit 0/1 override retained. WinDivert and Android remain4096, mode1 and deadlines unchanged; no mandatory expansion when capacity loss was absent historically. This is a capacity correction, not a promise of lower deadline expiry or a fourth-copy receiver receipt.

## Exact builds

Five no-probe production architectures PASS: Linux x64/ARM64 [52752460504](https://github.com/lly8666/wbd-next/actions/runs/52752460504) (57 targeted tests each, 114/114, including H3353 grade/rollback and cache backend scope); Android x64/ARM64 [52752460501](https://github.com/lly8666/wbd-next/actions/runs/52752460501); Windows x64 WinXDP+WinDivert [52752460509](https://github.com/lly8666/wbd-next/actions/runs/52752460509). Builds pinned to exact product object, qualification-only scripts separated from source. Native artifacts x64 Linux18241668767, ARM6418242033129; Android x6418242031990 ARM6418242435596; Win18241434499. These are evidence, not a new public release.

## Sparse real UDP, GE20 + 400ms, 120s 50pps 128B, no bulk TCP

36 same-run A/B pairs, 72 actual arms: A explicit short=0 both ends, B unset (default). Two directions are exercised by actual echo. Linux RAW 9 pairs on x64 (up/down echo); Android 9 pairs on x64 stock emulator; Windows 18 pairs both backends. Usually 6000 offers per arm, Windows scheduled6000 actual5994–6000. Outer original replay disabled; Android shared Normal server accepted explicit --outer-repair off and exact source configureOriginalOuterRepair(!DisableOuterRepair), but no actual shared-server outer counter log. Client real off readback present. All other arms outer-off receipts verified. Linux and Win native positive M4/Android RAW receipt, FEC generated/physical base/extra separate, no actual product failures in sparse matrix.

| Platform | Normal F4/5/6 echo miss A→B | Game2 F4/5/6 echo miss A→B | Game4 F4/5/6 echo miss A→B |
|---|---|---|---|
| Linux RAW | 1359→63 / 1264→58 / 893→67 | 664→7 / 673→8 /332→13 | 1→0 / 2→0 / 0→0 |
| Android RAW | 1462→43 / 1265→52 / 924→62 | 660→6 / 687→10 / 291→11 | 3→0 / 2→0 / 1→0 |
| Windows WinXDP | 1396→68 / 1386→82 / 972→50 | 608→5 / 616→6 /295→14 | see per-grade raw; combined below |
| Windows WinDivert | 1363→53 / 1425→53 / 938→49 | 591→9 / 555→11 / 318→9 | see per-grade raw; combined below |

Both Windows backends (F4–6): aggregate Normal echo7480→355, 450ms miss7480→464; Game2 echo2983→54, 450ms2983→60; Game4 echo23→0, 450ms1567→30, 500ms229→2, P99 455–464→421–423ms. Linux G4 450ms misses289/288/102→2/1/4; Android G4 280/237/106→1/2/3, P99 ~451–455→417–419ms. Normal/G2 successful-echo P99 rises roughly 20–30ms because delayed repairs recover samples formerly absent; timely loss is greatly reduced, do not equate conditional P99 with loss. All Game4 B zero echo missing in all platforms/grades. Raw receipts distinguish logical first copy from all physical lanes; Linux extra physical ≥99.856%, base B≥99.93%; Android Game sparse extra mostly >99.95%; Windows actual positive per-lane base+extra independently recorded. This is actual sender submission, not proof every packet reaches peer through GE.

## Actual outer cost and qualification

Linux RAW all 9 pairs dual-end CPU/GiB actual outer down: N −45.5/−51.2/−28.8%; G2 −29.3/−33.3/−18.6%; G4 −29.5/−27.4/−5.7%. Runner peak≤12.97%, owned/host drops0, observed GE19.04–20.60%. Android 18 formal CPU windows (guest/host 100Hz) and actual filtered pre-qdisc up/down skb bytes: dual-end CPU/GiB decreases ~14.4–48.6% across all nine pairs; absolute CPU seconds and sent bytes increase as intended. These are pre-GE real egress bytes, not nominal amplification or peer accepted bytes. Windows sparse no continuous≥95% core pressure, socket drops0. Windows native combined TX/RX physical packet CPU sec/million aggregate Normal91.27→58.19, G245.35→41.17, G442.94→38.21. Divert actual driver bidirectional bytes: client unit CPU/GiB decreased 8/9 pairs, G2F4 +4.25%; WinXDP lacks true TX byte counter, Linux peer lacks full directional byte receipt, so corresponding GiB metrics NA (no substitution of post-loss qdisc bytes or packet-derived nominal volume).

- Linux Actions 6/9 green, 3 red after real receipt: H3289 legacy batch witness `sum(batch.data)>0` invalid at sparse rate. Actual native fallback single() at `v4_game_public_kernel.rs:2041–2044`, stop data counts only ready recvmmsg batch; five red arms actual all6000, socket frames and zero owned drops, true lane/base/extra accounting. Original strict13/18 retained; corrected sparse actual18/18. No reruns.
- Android sparse 6/9 green, 3 Normal false-red after Stop because shared server does not emit required marker. Explicit server config and exact call site documented, actual client enables0, all18 actual 6000 offers/Stop. No fabricated server runtime counter.
- Windows 12/18 green, six Normal post-observation KeyError original_outer_repair_effective, original business=PASS/owned_stop=PASS. All 36 raw arms independently verified native exact outer OFF with actual counter and actual gate, FEC lane, finite offer, echo, Stop and zero socket drops. No reruns.

## WinXDP 4096 vs default8192 long-stagger full load

[52753509215](https://github.com/lly8666/wbd-next/actions/runs/52753509215), exact cbbb Windows and Linux binaries, same-run 60s clean Game4 mode2 single TCP UP, one variable: native cache explicit0 vs unset. Off/F0/F6 all 3/3 pairs PASS; Linux peer cache8192 in both. Short settings same.

| Grade | lane4 capacity evictions | peak B | business Mbps | true base repair lane4 A→B |
|---|---:|---:|---:|---:|
| Off | 33,619→0 | 4677 | 187.52→186.34 | not applicable |
| F0 | 710,052→0 | 5011 | 211.23→189.50 | 112168/195192 (57.46%)→177458/177666 (99.88%) |
| F6 | 2,228,965→0 | 6176 | 163.35→124.55 | 79323/1322035 (6.0%)→1060191/1062503 (99.78%) |

Positive M4 base repair receipts (not staged count); Off lane4 schedule capacity not independent per-lane actual M4, aggregate driver receipt separately. Lower inner throughput with true configured fourth-lane copies is not regression in completeness. Windows CPU sec/million actual TX+RX packets Off6.412→6.471 (+0.9%), F0 6.465→6.657 (+3.0%), F6 5.674→5.280 (−6.9%); no true WinXDP bidirectional byte counter, CPU/GiB NA. Forward UDP/voice zero loss, Ping60/60 each arm; voice100 P99 Off21.29→23.30, F0 25.19→22.69, F6 32.36→30.99ms. Reverse echo misses Off153→195/6000, F0 110→119, F6 92→257 (B5999 actual), WSL/host saturation and F6 A guest softnet drop/link pressure limit causal CPU/reverse quality comparisons. No claims beyond real capacity correction.

## Android heavy mixed quality check

[52753508990](https://github.com/lly8666/wbd-next/actions/runs/52753508990): three proposed same-run GE20 F6 mixed 8 TCP UP + voice/UDP/Ping, 60s, original outer replay ON. Normal both arms invalid before traffic (AVD foreground window focus false, not product outcome); G2/G4 4 actual arms.
G2 F6 TCP39.78→45.54M, voice missing188→60, bulk UDP361→126, P99423→426ms, outer CPU/GiB −0.22%, client original physical repair93.10→98.14%, optional B90.58%, server99.93%.
G4 F6 TCP32.96→30.63M, voice89→97, UDP193→274, P99427→428ms, outer CPU/GiB+7.15%, client original repair85.14→81.94%, optional client4.49%/server33.55%. Both host and emulator saturated; cannot attribute all differences solely to optional enhancement. Keep explicit rollback, no claim that sparse enhancement repairs pre-existing saturated RAW Game4 scheduling. No rerun; Windows full-load short-specific comparison not performed separately, cache verification is the distinct 4096/8192 change with same short default. Earlier H3351 Linux mixed comparison retained.

## Reproducibility / evidence

- Linux RAW runs and actual logs: [52752460504](https://github.com/lly8666/wbd-next/actions/runs/52752460504), `docs/evidence/M0/H3353-LINUX-RAW-SPARSE-COMPACT.json` and three raw blobs.
- Android sparse [52753509071](https://github.com/lly8666/wbd-next/actions/runs/52753509071), `docs/evidence/M0/H3353-ANDROID-SPARSE-COMPACT.json` and nine raw/verdict objects.
- Windows sparse [52754038624](https://github.com/lly8666/wbd-next/actions/runs/52754038624), `docs/evidence/M0/H3353-WINDOWS-SPARSE-COMPACT.json` and three raw+observer receipts.
- WinXDP cache `docs/evidence/M0/H3353-WINXDP-CACHE-COMPACT.json`, raw Off/F0/F6 markers and actual artifact IDs.
- Android mixed `docs/evidence/M0/H3353-ANDROID-MIXED-COMPACT.json`, raw full job logs including invalid Normal.

Only H3353 runtime files selected, qualification workflows remain on reused isolated branch; no main merge, no new release/package delivery. Build/actual evidence does not prove physical AX200, mobile handset, public Internet, all IPv6 possibilities, or every platform's saturated quality. 
