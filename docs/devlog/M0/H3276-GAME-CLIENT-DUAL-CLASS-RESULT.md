# H3276 — Game client opt-in Local + Middle TCP admission

UTC 2026-12-26. Product candidate on independent `experiment/h3276-game-tcp-admission`, base H3273 exact `234f54edc3d6e074df072af11d9545946fad3b0e`; freeze `c56a46c650455f33bfe98b1125914dd14667d38c`, [Action 51902466744](https://github.com/lly8666/wbd-next/actions/runs/51902466744), native x64 build/standalone Rust tests plus 2/2 paired jobs all SUCCESS. Source blobs ingress fair `5760c8bfb7de45db670bf0e9a054bba7be888ca4`, embedded `5174783c60bb905ca89c1fa01ed72f8b272cf3cf`. No central change.

H3275 actual Game baseline established some UP tails primarily stall local connection, others stall response completion/FIN; no comparable short-business failure DOWN. Do not copy H3272's Normal server Middle-only treatment. Candidate cold Linux Game client only explicit `WBD_H3276_GAME_TCP_ADMISSION=1` (default off). Both existing TCP classes independent live occupied tuple counts, strict structurally known TCP only, per-class≥32 and base count within8 of existing dynamic hard limit, already-represented≥8 early refusal. Original Normal policy32/8 and its per-class threshold unchanged. No SYN/port priority, no crossing class/tuple FIFO, no added seats or quota, no new scheduling or FEC policy. Existing Elastic reserve32 and base128 stay original; unknown/ICMP/UDP admission unchanged. Existing game lane copies, deadlines, owner 8-input turn, sequence validation and existing logical owner handoff/Stop are untouched. A same-epoch mode handoff retains original logical mailbox; no forced rebind, no claim of dynamic default mutation.

Same-host cross-order client UP only 8 unlimited bulk TCP + 80 client short 128B request /4096B response + 2Mbps 192B UDP, 100ms RTT GE20 with exact original Game Fixed6 grade, 40s formal, no external/app rate, no full-flow ACK probe/echo/sparse/H3271 Normal witnesses. All four arms real authenticated Game, exact bulk hashes/EOF and short nonce match, Stop, qualified UDP sequence and socket0. Actual client flag0/1, server unset; Game2 both capacity160; Game4 client160/server128. No production default chosen.

| Mode | short ≤2/5/8s OFF→ON | overall short p95/p99 ms OFF→ON | TCP Mbps | CPU s/GiB | UDP missing /52083; p99 ms | gateway success; p99 |
|---|---|---|---|---|---|---|
| Game2 Fixed6 UP |80/80/80→80/80/80|1224/1326→1235/1943|144.237→144.132 (−.07%)|124.429→124.769 (+.27%)|10→13;59.28→57.69|37→39/40;114→114ms|
| Game4 Fixed6 UP |77/80/80→80/80/80|1865/4342→358/1312|170.126→172.749 (+1.54%)|111.358→109.771 (−1.43%)|1→2;58.67→57.67|38→36/40;114→117ms|

| Mode | connect p95/p99 ms | request transfer p95 | response first p95 | response complete p95 | response FIN p95 |
|---|---|---|---|---|---|
| Game2 |15.22/1046→14.62/1039|279→158|54.4→52.6|151.4→53.5|401.4→2.7|
| Game4 |1054/2053→13.44/1024|1152→162|561.9→53.2|669.8→55.3|3.4→2.8|

Actual candidate map consistency (all invariant_errors0, consistent=true, inactive/known0 at Stop):
- Game2 client Middle activations133/scanned4280/early193/low admitted670, Local45/4507/8001/1279. Client refused Middle11859→4085, Local7015→8138, Elastic0 always, no UDP eviction, peak142 both.
- Game4 client Middle456/14946/1853/3710, Local96/9106/10765/2527. Client refused Middle36526→12803, Local8893→11182, Elastic0 always, no UDP eviction, peak146→149. Server no gate, refused Middle428→479 (capacity128 peak112). 
- Gate is intentionally an early refusal of concentrated class/tuple already represented, so aggregate Local refusal can rise while sparse short connection tail improves. Cannot infer packet-level per-nonce refusal from aggregate metrics alone.
- FEC source planned/sent Game2 806118/805146→805758/804767 (99.879→99.877%), expired174→166; Game4 932199/930434→944842/943758 (99.811→99.885%), expired291→144. All four actual source parity copied=offered, profile6 lanes2/4 unchanged; no FEC downgrade.

Game2 artifact17894258423; Game4 artifact17894393449. 
**Decision:** Game4 Fixed6 client opt-in demonstrates real useful candidate quality (local connect and response tail improve, overall p95−80.8%, no material throughput/CPU cost). Do not claim gateway ping is completely repaired; small-sample success drops from38 to36. Game2 has better response stage tail but no meaningful overall p95 improvement and a higher p99 (all80 within2s). Retain Game2 original default. Game4 default not changed here; candidate can be qualified only in proven Fixed6 client scope, not extrapolated to server, downlink/Off, Windows, Android or physical network. No further parameter sweep or tests initiated by H3276.
