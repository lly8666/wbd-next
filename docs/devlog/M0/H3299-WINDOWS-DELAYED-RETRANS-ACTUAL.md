# H3299: Windows native delayed Middle DATA retransmit qualification

## Scope and outcome

- Exact **tested** product `a854de6547c311d3a0f3aabc355973eb901605a0`, native no-probe build [52052142823](https://github.com/lly8666/wbd-next/actions/runs/52052142823), all four packages passed. Windows package and Linux peer are the same exact source.
- Actual WinXDP/Wintun original CLI + routed WSL Linux native peer, [52053294898](https://github.com/lly8666/wbd-next/actions/runs/52053294898), fixture HEAD `32f8141c56b10408fb9600095fa90b4ba41b5982`: **2/2 jobs, both 0/1 arms PASS**. Normal Off GE5 and Game2 Off GE20 each ran on its own held runner, sequential 0 then 1; no repeated business arms. Game2 stronger loss was intentionally chosen to induce Middle retransmission; comparison **only within each mode**, not across different runners/loss.
- 400 ms added RTT (200ms each actual routed direction; no artificial jitter or fixed bandwidth cap), Gilbert-Elliott netem native unseeded draws, same original authenticated outer tuple classification. 45-second two TCP uploads with 16 Mbit/s per stream app pacing, small and bulk 100pps UDP each, 50/100pps echoed voice and direct 5pps RTT control. No forced one-core saturation or hidden product experiment flags. CPU observed both Win host and WSL guest. Linux peer observed only (0) in both arms; this is Windows client uplink functionality. Short original bidirectional smoke and clean owned Stop also passed.
- Opt-in pure FIFO: every **actually copied** marked Middle retransmit DATA sends one extra after at least 20ms; no 10% budget, no extra capacity preflight, no expiry, normal M4/FEC/queue rules. No new network timer thread, no new logical TCP receipt or recursive copy. Do not default enable. Results of other platforms/modes are separate.

## Actual same-host 0 → 1

| Metric | Normal Off GE5 | Game2 Off GE20 |
|---|---:|---:|
| TCP delivered business Mbps | 30.894 → 31.338 | 20.385 → 24.504 |
| TCP max no-RX seconds | 0.857 → 0.818 | 1.092 → 0.808 |
| Win process CPU core equivalent | 0.098 → 0.106 | 0.144 → 0.236 |
| Linux guest process CPU core equivalent | 0.146 → 0.159 | 0.238 → 0.328 |
| Win process CPU s/GiB | 32.37 → 34.42 | 71.00 → 97.85 |
| Linux guest process CPU s/GiB | 48.26 → 51.97 | 117.54 → 135.90 |
| Win whole runner mean busy % | 27.82 → 28.98 | 37.89 → 46.72 |
| Win whole runner max sampled busy % | 36.49 → 37.09 | 45.12 → 69.33 |
| Linux guest whole mean busy % | 12.50 → 13.50 | 19.41 → 23.92 |
| Linux guest max sampled busy % | 18.06 → 17.27 | 25.31 → 36.56 |
| Outer router actual forwarded up MB | 216.728 → 228.350 | 291.130 → 367.506 |
| Outer router actual forwarded down MB | 8.887 → 13.648 | 19.024 → 34.646 |
| Outer router up drop % | 4.827 → 5.093 | 20.203 → 19.974 |
| Outer router down drop % | 5.498 → 5.204 | 20.105 → 20.116 |
| Small UDP missing/4500 | 133 → 139 | 251 → 374 |
| Bulk UDP missing/4500 | 147 → 143 | 288 → 311 |
| Voice50 RTT p95 ms | 404.359 → 404.216 | 834.763 → 838.134 |
| Voice50 RTT p99 ms | 838.961 → 834.314 | 895.545 → 918.999 |
| Voice50 deadline +50ms misses /2250 | 229 → 242 | 453 → 479 |
| Voice100 RTT p95 ms | 403.874 → 404.196 | 836.673 → 838.978 |
| Voice100 RTT p99 ms | 834.377 → 833.337 | 898.181 → 934.237 |
| Voice100 deadline +50ms misses /4500 | 459 → 460 | 1005 → 956 |
| Direct RTT p95 ms | 1.724 → 1.786 | 1.966 → 2.055 |
| Gate release skew ms | 1.176 → 0.543 | 0.925 → 2.241 |
| Real copied original retransmit packets | 7222 → 7748 | 8961 → 10386 |
| Real copied original retransmit inner bytes | 9854890 → 10568860 | 12037771 → 14031290 |
| Extra real copied packets | 0 → 7748 | 0 → 10386 |
| Extra real copied inner bytes | 0 → 10568860 | 0 → 14031290 |
| Extra not copied | 0 → 0 | 0 → 0 |
| Pending FIFO max entries | 0 → 61 | 0 → 69 |
| Pending FIFO max allocated byte capacity | 0 → 83509 | 0 → 93357 |

All arms had exact two-stream TCP hashes/EOF and real STOP ownership/ring settlement; both pairs offer 4500 small and 4500 bulk datagrams per arm with **zero duplicates**, and all four observed genuine outer packet loss in both directions. Both matched offer counts, all gate release skews below 100ms; neither runner had a sampled whole busy interval >=95%. Direct RTT is a same-clock control, not an assumption that WSL jitter is zero. The voice deadlines count both missing echo and RTT exceeding its own idle median +50ms, not one-way latency.

Both enabled arms had `retained == scheduled == dispatched == receipts == actual_copied` (Normal 7748, Game2 10386), all byte conservation receipts true, zero `cap_blocked`, `not_copied`, `cleared`, and `pending`; disabled arms had no extra scheduled/copies. Dispatch delays Normal 20.000–27.500ms, average 20.686ms; Game2 20.000–29.412ms, average 20.387ms. These measure copying to due dispatch, not physical arrival. Real M4 copy receipt follows dispatch.

Normal TCP throughput +1.44%, Win CPU/GiB +6.32%, forward outer bytes +5.36%. Game2 TCP throughput +20.21%, Win CPU/GiB +37.82%, forward outer bytes +26.23%; small UDP loss increased. Normal modest gain is not decisive, Game2 substantial gain trades outer load, CPU efficiency and sparse UDP loss. One unseeded held pair per mode is functional confirmation, not a population-level performance claim.

Game2 tested source's `original_copied_inner_bytes` denominator includes some generated ACK/control; the exact `retx_copied` and `actual_copied` counts/bytes above are unaffected. Do not compare denominator ratios as equal to Normal/Linux DATA-only telemetry. A separate Win-only followup corrected the telemetry predicate without changing functional dispatch (compile positive, no repetition of actual business).

## Exact artifacts

- Normal Off [17953371941](https://github.com/lly8666/wbd-next/actions/runs/52053294898/artifacts/17953371941), 486089 bytes, `sha256:b17441b885768be19d234c3762e9c1de2040fbd7b1048749d89d3d0c4144906a`.
- Game2 Off [17952788658](https://github.com/lly8666/wbd-next/actions/runs/52053294898/artifacts/17952788658), 474690 bytes, `sha256:4b7ac37a14919e5138f5b834a0880ec0fcc225b9dbc88c44fde8a4b3e7c0325b`.
- Native Windows package 17952434510; Linux x64 native peer 17953600644, run 52052142823. Artifacts contain `result/outer-win-starvation/result.json`, per-arm source/ABI/owned-runtime logs and raw endpoint/CPU/qdisc measurements.
- A workflow-registration-only failure 52053032725 contained zero jobs; fixed runner.environment expression scope before the sole successful actual paired run. No business repetition and no WSL retry rerun.

