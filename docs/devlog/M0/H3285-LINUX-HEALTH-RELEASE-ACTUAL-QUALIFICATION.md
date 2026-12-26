# H3285 exact no-probe Linux sustained mixed-business qualification

Source `4cf2d1d3e55f898922994fb534f79262e29547f9` (corrected Windows-only ABI source `628245895acdba15f9af87856b35b434be206618` has no Linux/Android product delta per integration audit). Actual Linux x64 no-probe native run [51942194149](https://github.com/lly8666/wbd-next/actions/runs/51942194149); ARM actual release-package peer from [51942295688](https://github.com/lly8666/wbd-next/actions/runs/51942295688), same original manifest source/features and SHA256SUMS. Native build feature evidence: production_release=true, test_probe_exports=false, rust_features=[m0_v4_embedded_go,fec2_product_record,native_fec_acceleration]. Fixture source branch `experiment/h3285-health-regression`, dispatch [ec1ba9cc](https://github.com/lly8666/wbd-next/commit/ec1ba9cc950e471d9514aa6d5d128ec30a1ea7cd), actual [51943062250](https://github.com/lly8666/wbd-next/actions/runs/51943062250).

## Method and qualification

Real independent Linux network namespaces and original native authenticated clients/server and application endpoints. 110 s formal receiver-window; 8 load TCP streams (4 up/4 down clean; 8 up weak), each with full hash and EOF, 2 Mbit/s 192-B UDP bidirectional continuously, 24 exact 128B req/4096B short transactions spread over early/mid/late windows, real gateway Ping using isolated fixture-owned /32 route, independent 1 Hz native process/worker/host core CPU records, same PID per leg and final actual Stop/TUN/namespace cleanup. No WBD probe or other experiment override (actual process readback both empty). CPU cores are total process CPU / observed wall-clock loaded time (not isolated Rust core cost). Health copy is actual local M4 accepted; opposite RX is unique authenticated actual control, not inferred from payload delivery. Event clocks bounded to actual application gate. Counts below are event records in the loaded window, not all packets over lifetime. Normal Auto Health/Quality is higher-frequency existing control and must not be mistaken for new 15s periodic behavior. ZIPs separately downloaded, SHA256/CRC verified.

## Four candidate actual legs

| Mode / ISA | Receiver up/down Mbps | UDP lost up/down (each 143220 offered) | UDP P99 up/down ms | ICMP received/sent P99 | Loaded short ≤2s/total | Server/client cores | Actual loaded local TX client/server + opposite authenticated RX |
|---|---:|---:|---:|---|---|---|---|
| Normal Off x64 clean | 494.88 / 602.65 | 0 / 0 | 0.683 / 1.780 | 220/220; 1.2 ms | 24/24 | 1.163 / 1.357 | client 7/7, server 7/7 |
| Normal Auto ARM clean | 180.21 / 268.14 | 0 / 0 | 1.790 / 2.962 | 220/220; 4.9 ms | 24/24 | 1.199 / 1.333 | client 210/210, server 210/210 (Health/Quality) |
| Game4 Fixed6 x64 clean | 46.20 / 47.62 | 0 / 0 | 4.855 / 1.907 | 220/222; 12.9 ms | 24/24 | 1.340 / 1.461 | client 7/7, server 7/7 |
| Normal Fixed6 ARM weak 400ms GE20, upload | 501.22 / — | 72 / 230 | 217.821 / 204.499 | 220/223; 418 ms | 24/24 | 0.841 / 1.156 | client 7/5, server 7/5 |

Every candidate 8/8 TCP exact+EOF; all intended bulk directions had receiver bytes each of the 110 seconds. Positive true Health TX and peer authenticated RX both directions in all four candidate legs. No terminal Health timeout. Both owners Stop return 0, owned TUN and all namespaces removed. Clean legs and candidate weak pass their own hard business gates. Raw artifacts: [Off 17909998212](https://github.com/lly8666/wbd-next/actions/runs/51943062250/artifacts/17909998212), [Auto 17910390975](https://github.com/lly8666/wbd-next/actions/runs/51943062250/artifacts/17910390975), [Game4 17910241395](https://github.com/lly8666/wbd-next/actions/runs/51943062250/artifacts/17910241395), [Fixed6 pair 17909199836](https://github.com/lly8666/wbd-next/actions/runs/51943062250/artifacts/17909199836).

## Weak same-host matched baseline versus new no-probe

Baseline frozen native `5df8f4743b7e2fdcb7dcea145cb7db7d019d3632`, old actual release-equivalent package with probe features compiled, no run-time probes set; candidate exact newer production no-probe package. The effect is the total release change, not a causal isolated Health-only effect. Each leg 8/8 TCP exact, 110/110 positive receive seconds, loaded 24/24 short ≤2s, both Stop zero, exact owned route and cleanup. Actual kernel loss ~19.98/20.00% old and ~20.12/20.00% new from load-period tc offered/drop counters, same 400ms RTT. 

| Metric | Old | New |
|---|---:|---:|
| Formal UP Mbps | 487.96 | 501.22 (+2.72%) |
| UP UDP missing /143220 | 70 | 72 |
| DOWN UDP missing /143220 | 257 | 230 |
| UP UDP P99 ms | 217.905 | 217.821 |
| DOWN UDP P99 ms | 204.713 | 204.499 |
| Gateway Ping received/sent | 220/225 | 220/223 |
| Gateway P99 ms | 418 | 418 |
| Server/client cores | 0.834 / 1.148 | 0.841 / 1.156 |
| Post-load short exact / ≤2s / ≤5s | 7/8 / 6 / 6 | 8/8 / 7 / 8 |
| Actual copied / peer seen events under load | no new marker | 7/5 both directions |

Original pair CI correctly red: sole baseline business hard-gate failure a genuine post-load short transaction timeout (10.010s), another exact but 6.457s; candidate post-load 8/8, slowest 3.801s. Candidate own qualification=true, Health witness=actual_both in both directions. Do not erase baseline red or claim causality from one matched host. Candidate actual published Health STOP server accepted13/failed1/blocked0, client accepted16/failed0/blocked0; server unique seen12, client unique seen11 (whole lifetime includes setup/idle/Stop, no equality requirement under actual loss).

The original Win failures in the same run were independent actual *product* no-probe C ABI export failures at startup, not Linux product failures or benchmark failures: Game4 `wbd_m0_win_game_native_v5_start` and Normal `wbd_m0_win_native_v3_start` missing. Win release withheld, corrected Windows-only ABI source requalification separate. Android initial action-pin typo and child GITHUB_SHA fixture provenance failures occurred before business; Android actual run separate. No new Linux test needed for Windows-only ABI cfg correction. Physical NIC, real public Internet, physical phone performance and live zero-credit stall episodes are not established by these Linux results.
