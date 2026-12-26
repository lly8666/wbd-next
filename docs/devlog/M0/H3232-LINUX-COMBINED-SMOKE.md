# H3232 integrated Linux combined smoke — exact frozen product

UTC 2026-12-26. One same-runner matched pair only, no new build or product edit. Combined exact source `2cff6e1bad8ea9f6956af0410e0eea39d8885577` on `experiment/h3232-uplink-integration`. Linux x64 peer build [51878403115](https://github.com/lly8666/wbd-next/actions/runs/51878403115), artifact17885035744, successful build job160391747086. Independent fixture branch `experiment/h3232-linux-smoke`, fixture-only source `2b4b5eb5396adb59364d41586addc7cd7d0e33c6`; workflow verifies exactly two fixture paths differ from product, frozen SHA256SUMS and manifest source+architecture+glibc+native FEC. [Smoke run 51878985893](https://github.com/lly8666/wbd-next/actions/runs/51878985893) job160393630009 **SUCCESS**, raw evidence artifact17884962715.

## Exact scope and hard witnesses

Linux native Normal Fixed6, 4 unlimited TCP upload streams + offered 2Mbps separate 192-byte UDP + ping10.66.0.1, actual independent router up50/down250Mbps 100ms RTT GE20. Arms both use actual per-logical client L3 ledger; gate0 vs explicit45Mbps. Sparse env **truly unset** (asserted in fixture, removed before both child commands, row records unset). Both arms actual client START and STOP, map_consistent=true/invariant_errors0, sparse lazy active=false/activations0/activation_scanned0 under low native source pressure (not demonstration of pressured sparse benefit). No server sparse log or server ledger. Both arms client one logical ledger receipt, uncertainty0; OFF no relay gate receipt, ON gate rate45 fixed=true accepted_payload90,374,148B grants84,373 gated198,956 debt0. Actual budget charge exactly302,311,915B = ledger; no rebase; elapsed68.3448s includes setup/tail, do not mistake for formal window.
Both arms full unchanged Fixed6 applied, exact per-flow bytes/hash/EOF, receiver socket drop0, real UDP offer qualified ~2M, all four TCP streams deliver every formal-window second (40/40), both owned Stop. Repair planned/generated/driver_copied exactly equal, pressure/expiry0.

| metric | gate OFF | explicit45 |
|---|---:|---:|
| True formal-window TCP delivery Mbps | 28.180 | 12.716 |
| TCP app accepted Mbps (total payload /40s) |34.131|18.075|
| UDP loss |8.060%|0.209%|
| gateway ping success |38/40|40/40|
| gateway p50 / p99 ms |141/156|102/121|
| actual formal-window upstream qdisc delivered Mbps |48.600|36.145|
| actual formal-window upstream combined GE+overflow packet loss |49.664%|20.161%|
| actual formal-window downstream delivered Mbps |4.616|2.636|
| actual formal-window downstream combined drop |20.158%|19.903%|
| completed full-lifetime accepted L3 packet count |500836|345820|
| completed full-lifetime accepted L3 byte count |574596534|302311915|
| uncertain packets/bytes |0/0|0/0|
| client FEC repair planned/generated/copied |255671/255671/255671|177451/177451/177451|
| client CPU cores |0.1553|0.1057|
| server CPU cores |0.1252|0.0981|
| combined CPU seconds/GiB |80.78|120.05|
| TCP final tail bytes (not in formal window) |29,756,175|26,792,140|
| measured full business interval s |48.240|55.061|

Qdisc formal window derived independently from exact ZIP CPU samples nearest verified gate time and gate+40s (OFF40.300s, ON40.295s). Combined packet loss counts intentionally imposed GE plus queue overflow. ON approximate gross wire ~45M after 20% injected loss; no exact offered byte inference from packet loss. OFF max flow no-delivery gap0.605s vs ON0.248s. ON four flow window Mbps3.248/3.103/3.181/3.183. No computation efficiency claim; CPU busy fell but seconds/GiB rose as throughput fell. Strong reproduction of tested manual gate quality, not evidence for a fixed global default or adaptive bandwidth estimator. Sparse lazy default only scope/function witness here, pressure benefit established independently by H3226. No additional business matrix or package release requested in this smoke.
