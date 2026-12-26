# H3294 Linux ordinary flow-fair Game RX A/B — 2026-12-26 UTC

**Decision recommended:** batch processing clearly works in ordinary flow-fair, not just small-strict. Consider narrow Linux Game2 Off server and Game2 Fixed client defaults; do not extrapolate all modes/roles/platforms. Hold Game4 Off client because observed small-voice loss and deadlines worsened despite CPU efficiency. This is an independently observed CPU benefit rather than proof of alleviating socket overflow. No product/default edits or additional business tests.

## Immutable sources
- Exact current product `5bce1f1c651214d43ce312753cdd69fa97c50770`.
- Native workflow `7a337e8485f93a8afc3cb645adc23ae55a0d4c7c`, run [52024411994](https://github.com/lly8666/wbd-next/actions/runs/52024411994): 4/4 SUCCESS, Linux x64/ARM64 exact no-probe release manifest/hash, two existing batch scope/cursor targeted unit tests each passed, Android x64/arm64 native release manifest/hash. Native artifacts: Linux x64 17942081739, ARM64 17941734599; Android x64 17942320545, ARM64 17941971489; unit logs 17941419115/17941664991.
- Actual Linux fixture `2fce400b37f53a5651465f47f6b8d86ac8b94044` (`tools/h3294_game_rx_linux_pairs.py`, workflow `qa-m0-h3294-game-rx-linux-pairs.yml`), run [52025363095](https://github.com/lly8666/wbd-next/actions/runs/52025363095), 3/3 SUCCESS, all six arms qualified, 24/24 TCP exact hash+EOF. Artifacts:
  - Game2 Off UP x64 17942396462 / sha256:44a88d67428449123997fe4ab985104ea30b68ecbccf46b311a4cb57c69a53d1 (0 then 1)
  - Game4 Off DOWN x64 17942525891 / sha256:a4f8bd4710527caae9b6aea0472092f1ab2b8478759e22b26d0054c88f56790f (1 then 0; table normalizes)
  - Game2 Fixed6 DOWN ARM64 17942322536 / sha256:3ae8cfdb991998bab19e01d655ec5360947355183e01f30a272a1bd04a9e9791 (0 then 1)

## Method & hard gates
Both native Linux L4 TX/AF_PACKET RX. Exact real `--packet-scheduler flow-fair --client-priority normal`; both roles actual `WBD_CLIENT_QOS_APPLIED ... priority=0 small=false carrier=game2/game4 backend=l4`; D=0 and no D/C/B active witness, true FEC Off or Fixed6, no all-flow probes. Only receiver `WBD_H3289_GAME_RX_BATCH=0/1`; sender 0 both; packet statistics=1 both. Actual /proc env/worker affinity, distinct physical core groups sender/receiver, independent app CPUs (possible SMT overlap recorded), true netem25ms each, no link bandwidth cap. 4TCP 75s load, tiny bulk128B 12kpps, large1152B 2kpps, voice50 up/100 down echo, direct5pps. Actual owned Stop and TUN removed for both arms; native evidence checks XSK published=completed pending=0, owner start/stop and real credit capacity unchanged. All socket FD final incarnation1; 0 drops, application UDP sockets 0 drops, no AEAD/invalid/stale/TUN/commit failures. All six direct 375/375 load delivery and echo, latency ~50 ms P99. Ping, short and per-interval raw evidence available in original receipts/logs; no retry.

## Results (0 → 1)
| Case | TCP Mbps | Physical AF_PACKET offered/drop | RX worker CPU s | CPU/arrival delta | Receiver process CPU s / CPU/GiB | Nonempty average/peak |
|---|---:|---:|---:|---:|---:|---:|
| Game2 Off UP server x64 |386.62→385.43 (-0.31%)|7,639,981→7,622,194 /0 both|27.862→25.581|-7.97%|44.17→41.82 /12.119→11.507 (-5.05%)|4.889/8|
| Game4 Off DOWN client x64 |381.42→381.18 (-0.06%)|9,440,043→9,076,201 /0 both|30.167→25.865|-10.82%|51.94→48.20 /14.437→13.411 (-7.11%)|4.888/8|
| Game2 Fixed6 DOWN client ARM64 |215.46→214.22 (-0.57%)|10,846,535→10,763,077 /0 both|42.089→36.057|-13.67%|65.98→59.88 /31.347→28.599 (-8.77%)|5.705/8|

Actual batch calls/empty/observed/DATA respectively: Game2Off 2,393,398/1,048,863/6,573,349/6,562,397; Game4Off 2,523,394/838,176/8,238,040/8,226,701; Game2Fixed 2,541,975/794,631/9,968,458/9,954,273. All rejected/truncated/skipped ACK/terminal_unprocessed 0; peak8. Receiver raw DATA respectively 7,621,642→7,603,846; 9,401,811→9,037,954; 10,827,546→10,744,114. Physical offered minus raw contains control/parser/duplicate accounting boundaries, not labeled loss. Sender process CPU essentially one core (73.86→73.84,73.10→73.39,73.55→73.85); receiver not saturated. 
15s prelude usable sample span ~14s receiver CPU s 0.22→0.24, 0.35→0.38, 0.14→0.16; 10s tail ~9s 0.15→0.16, 0.22→0.25, 0.10→0.10. Small absolute increases (~0.1–0.3 core percentage point), not robust enough to infer idle penalty. 

### Real ordinary business
|Case|UP voice forward misses /3750|DOWN forward misses /7500|UP RTT P99 ms|DOWN RTT P99 ms|DOWN +50ms one-way deadline misses|UP/ DOWN echo misses|Gateway Ping|
|---|---:|---:|---:|---:|---:|---:|---|
|Game2 Off|1→3|0→0|51.787→51.866|51.600→51.660|0→0|1→3 /2→5|200/201→200/200, P99 55.0→54.4|
|Game4 Off|16→17|44→90|103.684→104.543|104.364→104.946|390→710|41→51 /51→103|200/203→200/205 P99 104→103|
|Game2 Fixed6|0→0|1192→1214|64.220→64.152|64.319→64.355|1192→1214|452→268 /1192→1214|200/200 both P99 53→53.9|

Voice denominator is actually offered in formal load windows, all exact planned. No claim the severe ordinary Fixed6 loss is cured; source overload persists and D deliberately disabled. Bulk tiny/large missing counts (0→1): Game2Off 782→976 /122→165; Game4Off 6298→11869 /969→1862; Game2Fixed 218351→228323 /18308→17411. Sender work-credit cap/peak160/160, 128/128,160/160 respectively, UDP refused+evicted 827+80→1061+88,2093+1363→3624+2519,149025+89268→158327+88880. Source counters cover multiple business directions/time phases, not same-sequence proof; Game2 Fixed loaded missing including reverse voice echoes ~238303→247216, near source rejected+evicted238293→247207, rather than AF_PACKET loss. Game4 Off source pressure increased but not all missing accounted by source counters; receiver Local/Middle refusals also substantial (peak128), no socket or cryptographic drop. No causal claim from one A/B about individual voice missing IDs. The Game4 Off quality regression is enough to withhold default in that scope.

Fixed6 FEC: server source 2,400,832→2,382,577; client systematic exactly2,400,832→2,382,577; parity offered/copied 3,012,935→2,989,475 exact; client reverse source809,279→807,946; server systematic809,278→807,945, one each unmatched, reverse parity offered1,014,683→1,012,944 copied1,014,681→1,012,942; expired server21→20/client0→1, failed/invalid/conflict/capacity/codec/state/frame all zero. No actual FEC change. No evidence of batch safety failure.

## Selection limits
CPU benefits robust across ordinary roles measured; source QoS remains independent. Recommend selectable Game2 Off server and Game2 Fixed Linux client, continue existing Linux Game4 Fixed server default. Do not automatically enable Game4 Off client after worsening voice/tiny/large losses, nor untested symmetric roles/platforms. Native Android builds are not Android business proof; separate Android pair report belongs to its owner. No conclusion on WinXDP. Prior Win→WSL 27.7% socket overflow was not reproduced by these tests. 
