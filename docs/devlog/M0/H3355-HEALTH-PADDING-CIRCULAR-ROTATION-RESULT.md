# H3355 — Health padding, circular quality and actual ownership

Date 2026-12-30. Base H3354 `4f32564c97812ea5284b637749e4be3cd4957543`; exact tested product `88e947da68da48b2fc25e409e02d5d45fb155dcf`. Scope: existing authenticated Health only and local telemetry/history selection; no new packets, threads, wire kind, BBR/FEC/scheduling or liveness changes. Main unchanged.

## Padding

The existing Health TLV retains original 10-byte idle prefix and optional 52-byte H3354 authenticated report. Random padding is independent: uniformly drawn length 0..256 bytes in addition to that report whenever the actual per-lane payload budget permits, default clamp 256, existing explicit diagnostic override still only narrows it. With a report: max Health body 318 bytes; without report: max266. Control payload remains capped by 512 bytes and actual MTU; short budgets preserve essential original Health/Quality and omit optional report or restrict padding. Parser accepts both forms and rejects 257 padding bytes, no new format/kind. Common native codec has u16 TLV lengths and is shared by WinXDP/WinDivert, Linux AF_XDP/RAW, Android RAW and Game lanes. Old product versions with 64B cap are not claimed compatible.

## Long uptime and lane rotation

Two bounded circular histories per authenticated quality owner, 720 rows each. Reserve once when actually sampled; expire old prefix and overwrite oldest only at capacity. Existing 5s downsample replaces the last row **in place**, before eviction, fixing an old full-ring corner case where repeated same-bucket reports could drop an extra oldest row. Echo lookup uses consecutive prepared IDs and direct ring index, not scan. Piggyback due check and preparation use a single lock. No extra per-packet clock or allocations. Only low-frequency existing Health samples enter the locked statistics state.

All time, sample and physical counters remain u64. 1e9-ns clock range ~584 years; at 1M packets/s a packet counter range ~584,000 years. No need to periodically reset real cumulative counters or complicate serial-number arithmetic for days of operation. Synthetic test advances **3 days/51,840** five-second sample intervals, crosses 2^32 IDs/base counters, forces repeated wrap of both ring storage heads, verifies invariant cap and directional 5/30/60 min loss, age, RTT, plus reordered old record rejection. This is simulated clock and real unit execution, not three-day measured hardware soak.

Game2/4 single physical-lane reauth/rekey already retains the same logical authenticated group statistics Arc and monotonic clock on both endpoints; old/current/candidate physical attempts are accounted once in existing batch paths before promotion/replay handoff, so no need to change Game path. Full group replacement or Normal fresh authenticated owner starts independent cumulative baseline; do not subtract old and new peer counters or present invented full 60-minute history. UI displays actual partial coverage rather than resetting the timebase.

Normal actual issue: shared-TUN Linux/Android candidate could publish Health quality prior to its ownership publication. Because app UI accepts increasing session IDs, an abandoned candidate could cause valid A updates to disappear. Candidate now invisible until successful first route publication or actual authenticated RX promotion; only then publish observed quality. No modification of route policy, Health clock, eligibility or payload/control scheduling. Windows already gated candidate/retiring owner; outer quality GUI previously remembered just 8 retired session IDs so a very late older one after many rotations could supersede active data. It now rejects all smaller same-process monotonic session IDs; reset only on true application owner lifecycle. Android already had monotonic comparison plus owner-token isolation and needs no Java change.

## Actual build and qualification results

Five production release architectures exactly built from `88e947da68da48b2fc25e409e02d5d45fb155dcf`; no test-probe exports. Linux x64/ARM64 [52787330133](https://github.com/lly8666/wbd-next/actions/runs/52787330133) each 31 native Health tests +35 Game lane tests +1 Normal true kernel-prefix ledger test, all pass. Includes actual execution of both new H3355 tests. Android [52787595217](https://github.com/lly8666/wbd-next/actions/runs/52787595217) x64/ARM64 native builds pass plus x64 host 31 Health units and Java parser; no Android physical handset rotation claim. Windows [52787595300](https://github.com/lly8666/wbd-next/actions/runs/52787595300) production package of WinXDP+WinDivert, 31 Health tests and 490 real WinForms self-checks, including >8 generation rejection. No new physical Windows rotation claim. Raw build log selections and artifact hashes in H3355-BUILD-RESULT.json.

[52788743996](https://github.com/lly8666/wbd-next/actions/runs/52788743996) uses exact release x64 native, no probes; one real 50pps 120-second UDP echo per mode, actual 400ms RTT and GE20 in one direction, outer replay off, configured 30-second rotations. Both endpoints real clean owned Stop and namespaces removed.

| Scope | Normal Auto AF_XDP | Game4 Fixed6 RAW |
|---|---:|---:|
| Real authenticated rotation success | 4 full owner promotions (gen2..5) | 4 single lane changes, lanes1..4, unchanged group gen1 |
| Accepted display sessions | 1,2,3,4,5 | only1 |
| Candidate quality before actual promotion | none | shared group, no reset |
| Distinct peer samples | 20 raw report rows across separate auth scopes | 26 report rows, IDs 2..27 |
| Latest measured cover | generation5 15.504s; all first reports 0ms | 131.218s, never regressed |
| qdisc UP / DOWN loss | 0 / 19.249% | 19.869% / 0 |
| latest display UP / DOWN loss | 0 / 21.60% (short generation5) | 20.21% / 0.31% |
| Health RTT P50 / P95 | 400 / 400ms | 400 / 1138ms (sparse Health tail, not business UDP P99) |
| Formal app offered/receiver/echo | 6000 / 6000 / 5523 | 6000 / 6000 / 6000 |
| Strict actual Actions | RED, scoped quality/promotion proof only | PASS |

Game4 full strict PASS: distinct physical ports, all four hot slots rotated, 26 actual report rows, monotonically indexed IDs 2..27; no quality-session reset or history regression, 131.218s coverage. 100249/99933 physical attempt deltas. Good quality while actual qdisc UP20%, zero missing app echo. No claim all Grade/Windows/Android physical paths re-tested.

Normal strict workflow RED retained for two independent qualification reasons. First session exposed only one sample before initial 30s turn (zero-ms coverage); the test incorrectly demanded the next generation's zero-ms baseline be strictly lower than zero. Every new session 2,3,4,5 had first coverage exactly 0ms **and** was first displayed immediately after the corresponding real authenticated promotion. Four actual candidate-deferred receipts preserved old route, four promotions had native authenticated Health, all candidate visibility and session-order checks true; one older raw message arrived late and is correctly rejected by UI monotonic logic. Whole-process cgroup sampler also saw an ephemeral second child PID2778 in client's cgroup for one observation while main process path remained correct; strict one-PID CPU scope therefore false. No CPU comparison claimed. All 6000 offered/received, 5523 echoes consistent with impaired Auto, qdisc correct, endpoint-scoped loss free, socket drops zero, explicit outer repair off, both owned Stop success. Final window direction valid; at 30s rapid complete-auth swaps, partial age naturally resets and some first samples may be noisy. This actual evidence is sufficient for the targeted confirmed candidate gating and circular-state changes; no retry masquerading as strict pass.

Evidence: H3355-ROTATION-COMPACT.json, H3355-ROTATION-NORMAL-AUTO-RAW.json, H3355-ROTATION-GAME4-FEC6-RAW.json contain the full actual emitted reports and qualification details with original workflow archive SHA256. The two fixture scripts on experiment/m0-h3317-linux-fec-audit `eed438645c933307946c5f64c062eaac6ae105b6` do not ship with the product.

```feature-impact
{"kind":"updated","ids":["gui-config-feedback","android-root-client","idle-rotation-keepalive"],"reason":"H3355 existing Health independent 0-256B padding, capped circular long-run statistics, exact Normal promotion visibility and monotonic Windows quality session ownership."}
```
