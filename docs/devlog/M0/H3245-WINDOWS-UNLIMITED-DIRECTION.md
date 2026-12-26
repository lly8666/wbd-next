# H3245 Windows native unlimited cross-direction qualification

Product frozen `1769f1f27cd1254264ccee7cb06d5440a265211b` (H3243); experimental fixture branch only. Windows package run 51886932474/artifact 17888387370; Linux peer 51883279232/artifact 17886648791. Both candidate opt-ins disabled, existing recovery policy, manual wire/application rate caps disabled. Real Wintun/WinXDP and Linux AF_PACKET/TUN routed WSL peer; symmetric netem RTT100ms, GE0 for Off, GE20 for Fixed6/Auto, no rate qdisc. Four full-speed exact independent TCP streams plus 2 Mbps UDP; persistent bound raw ICMP with actual monotonic 900ms timeout, exact tuple witnessed at server TUN. TCP exact hash/EOF and owned Stop are mandatory. No claim of physical NIC or public Internet results. Cross-OS UDP absolute one-way clock was unqualified.

## Qualified no-ACK-probe normal offered load
Run [51888422776](https://github.com/lly8666/wbd-next/actions/runs/51888422776), all four jobs PASS. The probe is explicitly unset on both endpoints, retaining default ACK2 policy. TCP refers only to actual receiver's 40s window.

| Mode | Up TCP Mbps | Down TCP Mbps | Up UDP loss | Down UDP loss | Up Ping | Down Ping | Up/Down RTT P99 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| Normal Off | 434.53 | 369.84 | 0% | 0% | 40/40 |40/40|125/109|
| Normal Auto |194.01|159.25|0.0807%|0.336%|40/40|40/40|156/125|
| Game4 Fixed6 |116.64|55.23|0.238%|0.267%|39/40|40/40|125/109|
| Normal Fixed6 |277.184|148.839|10.407%|0.298%|34/40|40/40|359/140|

Jobs/artifacts: Off 160423916776/17888887991, Auto 160423917287/17889211168, Game4 160423917273/17888686792, Fixed6 160423917105/17888454711. Normal Off and Auto down-first; Game4 and Fixed6 up-first. Fixed6 successfully delivered all 34 loaded requests seen at server TUN, all 40 under DOWN. Same-session relative wall timestamps show request-to-TUN median ~239ms under UP versus 51ms under DOWN, reply-to-Windows ~53–54ms in both directions; no absolute synchronized OWD claim. Source Elastic work ~52,452 datagrams vs 52,063 offered plus preflight; active drop0, XDP credit-limited0/RX dropped0, FEC planned1,942,317/copied1,942,306. Windows process average ~0.349 logical cores but individual thread peaked one logical core per interval; mean process CPU not proof of absence of instantaneous single-thread bottleneck.

First exploratory [51887372961](https://github.com/lly8666/wbd-next/actions/runs/51887372961) passed 6/6 actual mode jobs, 24 real direction windows, with ACK probes enabled and high-PPS phases. Not production-default pressure evidence. Normal Fixed6 regular UP UDP loss7.917% vs DOWN0.307%, gateway P99 234 vs125ms. No-probe retest above establishes independent defect.

## Fresh Fixed6 direction-specific AF_PACKET witness
[51889257431](https://github.com/lly8666/wbd-next/actions/runs/51889257431), job160426573715/artifact17888219432, same physical runner, one fresh session per direction, complete owned Stop between directions. Normal Fixed6 only, no probe, true no rate. UP 276.311Mbps, UDP 49,722/52,063 (4.496% loss), Ping39/40 P50 219 P99 297ms; DOWN 153.766Mbps, UDP 51,968/52,083 (0.2208% loss), Ping40/40 P50 109 P99 140ms. TCP tail after actual window ~79.18MB UP,25.01MB DOWN not counted as actual throughput. Windows process avg0.324/0.244 logical cores, peak89.4%/64.2%; no application Linux UDP receiver socket drops.

UP Windows XDP published/completed2,803,684, credit_limited0; FEC source copied1,237,491, repair planned/generated/copied1,548,266 all equal, flight expiry0, pressure0. Elastic source lifecycle 52,364 vs actual offered52,063 plus ~301 setup. Server AF_PACKET PACKET_STATISTICS packets2,078,842 drops0, effective buffer8MiB. GE qdisc forward 2,177,205, drops547,231, offered2,724,436. Reverse down forward345,227 vs Windows XDP RX346,251 drop0. DOWN reverse-UP qdisc forwarded427,706 vs server AF_PACKET428,784; DOWN qdisc forward1,220,901 vs Windows XDP RX1,221,943. Extra boundary differences under high-volume UP are not proof of physical loss: qdisc excludes cold/postshape, matches outer addresses/server port instead of AF_PACKET exact 5-tuple, and kernel offload/packet accounting must be checked. Do not infer AF_PACKET socket pressure from missing difference when actual drops0. No new production optimization selected.

Pending narrow same-source link/softnet and sparse UDP stage-witness experiment, fixture fc0378e2594915b15fa04d9774b0f8ef03640645. No global A4/reserve expansion, no wire cap, no FEC/security changes.
