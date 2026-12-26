# H3275 — Game2/4 short-business unrestricted directional baseline

UTC 2026-12-26. Central base `2ef4996c847b3ca730e13b75a88a9512e20f8820`; exact native build `4e636ac16c7acd42bff69dcabeec174f30fc45cc` [Action 51898605559](https://github.com/lly8666/wbd-next/actions/runs/51898605559), ancestor with only four docs/feature records changed. Fixture `bb5e704218a7d6c72877aa4dcf31ceeddfe4d9d3`, [Action 51901830627](https://github.com/lly8666/wbd-next/actions/runs/51901830627), 2/2 jobs, 4/4 legs real cold-created Linux x64 authenticated Game2/4 Fixed6 GE20, same-host direction crossed. 100ms RTT unrestricted line, 8 unlimited bulk TCP, 2Mbps 192B UDP, ICMP real tunnel gateway, 80 short 128B request /4096B response exact half-close/EOF transactions. No full-flow probe, no H3271/Middle witness, echo/sparse absent. Original fixed grade6 and owned Stop verified, UDP socket and offer qualified. Game2 actual capacity160 on both roles; Game4 actual client160/server128. No product change.

| Mode | Direction | ≤2/5/8s (80) | short p50/p95/p99 ms | TCP Mbps | UDP missing /52083 | UDP p99 ms | ICMP success,p99 ms | client/server Middle refusals |
|---|---|---|---|---:|---:|---:|---|---|
| Game2 | UP |78/80/80|213/923/2579|154.82|9|59.05|38/40,114|16964/67|
| Game2 | DOWN |80/80/80|261/286/334|190.68|11|57.63|40/40,110|168/62|
| Game4 | UP |79/80/80|217/1247/2248|173.68|1|58.51|40/40,128|32073/238|
| Game4 | DOWN |80/80/80|249/290/1366|200.70|40|59.36|40/40,156|3504/776|

Game2 artifact17894440699; Game4 artifact17893679627. UP client Local refusals7378/8994; UP client peak145/146 of160, server peak112. UP main physical saturation partial, DOWN server core ≥95% 39/40 intervals in checked case. Actual source FEC Game2 UP repair 855736/857311/G4 947711/948738 (copied/planned) with exact copied=offered; no profile change. UDP missing very low, and all 320 application transactions succeed within five seconds, so unlike H3270/72 Normal server the Game DOWN path shows no severe short-business failure.

## Per-nonce root-stage distinction

All three >2s outcomes stall before local client connect itself: Game2 nonce21/75 ~2037/2048ms, Game4 nonce72~2039ms. These cannot be attributed to Middle response admission. Game4 UP connect p95~1039ms vs DOWN .74ms; Game2 UP connect p95~15ms but p99~2048ms. Other tails do occur after the origin responds: Game2 #77 response complete1392ms, #9 756ms, #10 553ms; #78/#51/#2 wait response FIN 706/416/389ms. Game4 #34/#35/#18/#43/#29/#47 response complete1063/773/764/755/589/665ms. Game4 #69 request transfer1151ms; several other Game4 top-tail records primarily stall local connect. No per-short-tuple native refusal witness here, so aggregate queue drops cannot prove each late transaction causal.

## Architecture and decision

Game `game_group_shared_tun_bind` uses original classified mailbox (base128, Elastic-only extra32 role-qualified), not Normal H3272 gate. Shared NativeTcpOwner and same Middle sender consumed in Game M4 original ≤8 source turns; authenticated FEC receive and non-FEC paths both attempt the bounded ingress. Game4 has its independent lane/copy/deadline pipeline, so a Normal server result cannot transfer automatically. A cold-created Game logical owner gets capacity/metadata at bind; existing authenticated same-epoch logical owner handed off to another mode retains its mailbox until Stop, not a forced recreation or immediate reconfiguration.

Do not select server Game admission: both DOWN pairs 80/80 within2s, UP server receipt comparatively healthy. Game client UP tail improvement worth one opt-in H3276 candidate, but Middle-only would miss the confirmed local connection delay. One candidate uses separate live Local/Middle TCP occupancy within original capacity; no FEC downgrade, no new quota, no priority by SYN/port/packet size, no broader parameter sweep. Outcome must show real improvements in connect/response stage, actual gate witnesses and no meaningful quality loss.
