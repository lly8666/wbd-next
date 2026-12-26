# H3253 — Game4 probe-free quality and reserved seats

UTC 2026-12-26. Product frozen `1769f1f27cd1254264ccee7cb06d5440a265211b`; H3243 build artifacts 51883279232, fixture `73c471fd1cfe938506993de00091e59144e1ee32`; [Action 51888736393](https://github.com/lly8666/wbd-next/actions/runs/51888736393). All four jobs PASS, 12 actual mixed legs: Game4 Off GE0 two same-host directions per architecture, Game4 Fixed6 GE20 crossed UP/DOWN × existing reserve0/32 both architectures. Same 100ms RTT, 40-second formal speed, 8 TCP unlimited + 2Mbps UDP (52,083 datagrams per arm), real gateway ping, exact bidirectional TCP hash/EOF, no outer or application rate, same original FEC. Explicit probe absent both endpoints; no TCP_PROBE_COST; real source capacities128/160 and reserved seats markers. Receiver socket drops zero; actual UDP monotonic one-way delay and ICMP measurements.

## Game4 Off baseline, both architectures
- x64 artifact17888986170: UP40/52083=.07680%; DOWN37=.07104%, source refused40/37; received UDP p99 50.92/51.80ms, gateway ping 39/40 P99 105ms vs 40/40 P99 101ms. TCP UP363.14/DOWN426.85 Mbps.
- ARM artifact17888838220: UP46=.08832%; DOWN65=.12480%, source refusal31/43 + downstream UDP eviction16. UDP p99 52.58/55.35 ms; ping39/40 P99 109ms vs40/40 P99 110ms; TCP192.21/312.70 Mbps.
- Thus actual clean baseline Off quality already near symmetric (unlike probe-on H3244).

## Game4 Fixed6 GE20 existing reserve32
| Arch/direction | UDP missing 0→32 | UDP p99 ms | Ping success (of40) | Ping p99 ms | TCP Mbps | CPU/GiB |
|---|---:|---:|---:|---:|---:|---:|
| x64 UP |2834→0|60.50→60.01|37→34|134→127|99.566→98.484|172.514→172.879|
| x64 DOWN |135→28|60.17→61.96|40→40|114→108|134.333→127.205|141.798→149.958|
| ARM UP |875→0|58.47→59.62|40→38|123→126|95.264→88.041|191.506→203.912|
| ARM DOWN |50→0|60.03→60.30|39→40|123→114|137.988→111.293|150.022→179.679|

Artifacts x64 17888474177, ARM17889255863. UP source pressure x64 2819 Elastic refusals +15 UDP evictions, ARM874+1, exactly all 2834 and875 losses; reserve32 both zero. UP actual source peak128→147/146 (capacity128→160). DOWN x64 source refusal104+28→25+0, ARM32+18→0. Original UDP loss UP5.441%/1.680% falls to zero, DOWN .2592/.0960→.05376/0. UDP p99 preserved approximately, but remaining ICMP success rates are not demonstrated improved on UP specifically (small 40 sample count). 
- x64 TCP UP -1.09%, DOWN -5.31%; CPU/GiB +.21%, +5.75%.
- ARM TCP UP -7.58%, DOWN -19.35%; CPU/GiB +6.48%, +19.77%. This is a significant tradeoff on this runner, potentially influenced by host/load variation but unproven; cannot be called slight or ignored. Both arms CPU pressure evidence retained. Recheck exact source true default independently; if large DOWN regression persists, qualify role-specific scope, not extrapolate symmetric benefit.

FEC exact profile6 lanes4 both sides. Source repair planned/sent:
- x64 UP 588578/585055→586710/583612 (~99.40→99.47%), expired595→550; DOWN766737/761744→734386/728405 (~99.35→99.19%), expired824→987.
- ARM UP569671/569113→535834/534789 (~99.902→99.805%), expired101→203; DOWN789069/786177→658352/654754 (~99.63→99.45%), expired431→580.
- No grade downgrade; parity copied and offered match or differ by a small count; unlike Game2 slight copy gaps where observed (e.g. x64 down reserve728405/728438). These must be reported, not claimed all exact parity.
 
## Decision
Select Game4 Linux shared-TUN reserve32 candidate for further exact actual default proof due major real UP UDP admission issue; tentative both roles only, not a final selection. H3254 needs real unset vs explicit0, hard cap readback, recheck large ARM DOWN cost and remaining UP ICMP independently. Game2 prior evidence H3251 stronger with virtually unchanged throughput/CPU. No true Android phone or native Windows client proof. No global cap, no reduction in FEC or change in protocol.
