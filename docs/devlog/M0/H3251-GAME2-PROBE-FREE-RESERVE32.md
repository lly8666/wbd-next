# H3251 — probe-free Game2 32-seat Elastic reserve

UTC 2026-12-26. Frozen exact product `1769f1f27cd1254264ccee7cb06d5440a265211b`, H3243 artifact job 51883279232. Fixture `e8cc6dd36714edf0b1eb05081ac46e3dc468a9c4`, [Action 51888171774](https://github.com/lly8666/wbd-next/actions/runs/51888171774). 4/4 runners completed valid pairs; 16 actual business arms, all TCP exact/hash/EOF and owned Stop, actual FEC lane/profile receipts, qualified 52,083 UDP sender/sequence/receiver count, zero receiver socket drops, actual UDP monotonic latency samples and ICMP 10.66.0.1. 100 ms RTT, 40-second formal 8 TCP + 2 Mbps UDP, no application or outer-wire rate limit. Same-runner crossed UP/DOWN 0/32. Explicitly unset all-flow ACK probe and hard assert no TCP_PROBE_COST records; all candidate switches otherwise default, no sparse experiment. Baseline actual capacity128; reserve32 actual160 and original TCP credits unchanged. Existing flags only; no product edit.

| Mode / arch | UP missing 0→32 | DOWN missing 0→32 | UP TCP Mbps 0→32 | UP UDP p99 ms 0→32 | UP ping p99 ms 0→32 | artifact |
|---|---:|---:|---:|---:|---:|---:|
| Game2 Off x64 | 13→0 | 0→0 |197.894→199.808 |51.46→51.20 |108→107 |17888428555 |
| Game2 Off arm64 |10→0|3→0|337.695→332.664|50.83→50.75|105→106|17888696541|
| Game2 Fixed6 GE20 x64 |508→8|27→10|100.639→100.126|58.68→58.94|123→120|17889200001|
| Game2 Fixed6 GE20 arm64 |485→5|5→1|297.505→297.427|58.46→57.52|112→106|17888717975|

Fixed6 source Elastic refusals UP 502→0 x64, 477→0 ARM; no UDP eviction. UP baseline source capacity peaked128; reserve peaks147/137 of160. Actual UDP loss x64 .97537→.01536%, ARM .93121→.00960%; down x64 .05184→.01920%, ARM .00960→.00192%. Confirms significant real product entry pressure even after removing the probe. Off baseline much less affected (.025/.019% UP); confirms H3244 probe overstated Game2 Off loss.

UP Fixed6 TCP change -0.51/-0.03% and CPU/GiB -0.40/-0.18%, x64/ARM; DOWN TCP +.06/+.07%, CPU/GiB -0.87/+1.04%. Off UP TCP +.97/-1.49%, CPU/GiB +1.27/+2.63%; DOWN TCP -.23/-.54%, CPU/GiB +.74/+1.22%. Main workers/individual core partial/full saturation preserved as real load, same-host counter-order. Fixed6 UP p95/p99 UDP x64 54.69/58.68→54.27/58.94, ARM52.59/58.46→52.66/57.52 ms. Ping success x64 Fixed6 39/40→39/40, ARM38→40; down all40. Off ICMP small-sample misses vary 0–2, delivered p99 ±1–2 ms; these are not evidence of a direction-specific ping loss cure.

FEC exact profile6 both roles, lanes2. Every arm reports parity copied=offered, retained_bytes=0. Actual UP source repair planned/sent x64 595526/594988→593756/593161 (99.910→99.900%), expired83→101; ARM1540200/1540176→1538890/1538889 (>99.998%), expired2→1. DOWN source x64 735059/732676→735130/732484 (99.676→99.640%), expired359→395; ARM1766973/1766893→1767743/1767669 (99.995→99.996%), expired5→7. Small variations; no reduction in configured FEC or observed material collapse in repair fulfillment. M4 reject source UP x64 71521→68885 ARM216609→216609, raw driver reject subcounters all0.

Decision: Existing Elastic reserve32 is selected for Game2 Linux shared-TUN as a *candidate* for default; especially valuable Fixed6. Game4 scope waits H3253 probe-free result. Exact source true unset vs explicit0 and actual 160/128 readback required before integration; no claim for Windows native client or physical Android. Explicit all-shared scope and all override values preserved. No rate cap or FEC downgrade.
