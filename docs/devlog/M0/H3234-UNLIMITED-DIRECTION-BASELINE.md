# H3234 unrestricted outer link direction baseline

UTC 2026-12-26, user's instruction: optimize unrestricted uplink/downlink first. Experimental evidence only. **No product source modification; no application cap or external line rate cap; no manual gate.** Frozen exact H3232 source `2cff6e1bad8ea9f6956af0410e0eea39d8885577` with successful 5/5 native builds [51878403115](https://github.com/lly8666/wbd-next/actions/runs/51878403115), reuse Linux x64 build artifact17885035744 and ARM artifact17885086131. Fixture-only `5cecd660a8cb241f67d7a0f1b8d820c2c272b58d` branch `experiment/h3234-unlimited-direction`. [51879788703](https://github.com/lly8666/wbd-next/actions/runs/51879788703) all **8/8 paired jobs (16/16 real legs) SUCCESS**.

## Qualification

Up/down crossed order, same runner, same product, same 2 vCPU masks for server/client within each pair; allocated complete physical sibling groups wherever possible. Actual ARM 4 separate physical cores [0],[1],[2],[3], server[0,1], client[2,3]; actual x64 groups SMT [0,1]/[2,3] or [0,2]/[1,3], each endpoint one independent physical core (two logical CPUs). Zero physical group overlap in all pairs. A4 existing default server can run only if actual independent spare physical core; actual pins/helper jobs below; no client A4 promotion. Report direction paired within a machine, not ARM vs x64 absolute comparison.

Actual independent forwarding qdisc both directions netem50ms delay, GE0 no loss or GE20 equal injected pattern, limit262144. All namespaces inspected: no tbf/htb/cake or netem rate parameter, existing endpoint FQ left intact; no external cap. Original internal BBR env unset (retain product configuration), all application TCP targets0, H3227/H3225/H3220 gate env unset and absent stop receipt. Sparse default truly unset, Normal client start/stop and map consistency verified; no server sparse receipt. Existing FEC grade unmodified, actual Fixed6 applied. All arms TCP bytes+SHA/EOF exact, qualified UDP actual 2Mbps offers and receiver socket drops0, both owned Stop, gateway Ping10.66.0.1. Formal receiver throughput40s excludes tail; tail exact separately. Actual per-worker affinity and CPU/core sampling each ~1s; strict clean pairs have no core or hottest product worker >=95% in either arm. Saturated/mixed arms cannot support a claim of unconstrained CPU-limited absolute throughput, but are useful bottleneck evidence.

## Paired business results, UP / DOWN

| pair | formal TCP Mbps UP/DOWN | UP relative DOWN | UP client main M4 avg / intervals>=95% | DOWN server main M4 avg / intervals>=95% | actual A4 server helper jobs UP/DOWN | UDP loss UP/DOWN | gateway success /40 UP/DOWN | CPU tag |
|---|---:|---:|---:|---:|---:|---:|---:|---|
|ARM Off 1|484.55/484.11|0.09%|71.5% (0/40)|53.6% (0/40)|141/83000|0.000/0.046%|40/40|strict clean|
|ARM Off 8|672.92/800.04|-15.89%|97.1% (39/40)|94.9% (34/40)|43/2093|0.000/0.000%|40/40|CPU-pressure tagged|
|ARM Fixed6 1|302.06/419.61|-28.01%|93.9% (36/40)|89.4% (14/40)|12758/73394|0.071/0.058%|39/39|CPU-pressure tagged|
|ARM Fixed6 8|300.32/377.57|-20.46%|96.3% (39/40)|94.9% (35/40)|22967/2294|0.123/0.221%|40/40|CPU-pressure tagged|
|x64 Off 1|471.64/476.25|-0.97%|96.3% (36/39)|83.6% (0/39)|0/0|0.000/0.000%|40/40|CPU-pressure tagged|
|x64 Off 8|424.04/526.20|-19.41%|98.1% (38/39)|95.4% (33/39)|0/0|0.000/0.000%|40/39|CPU-pressure tagged|
|x64 Fixed6 1|472.25/469.14|0.66%|82.5% (0/40)|71.4% (0/40)|0/0|0.029/0.067%|40/40|strict clean|
|x64 Fixed6 8|498.16/591.38|-15.76%|96.2% (39/40)|95.7% (37/40)|0/0|0.038/0.046%|39/40|CPU-pressure tagged|

Two truly unsaturated single-flow pairs (ARM Off, x64 Fixed6) show near symmetry (+0.09%, +0.66%), possibly already approaching original per-flow BBR setting, not a proof that single-flow capacity is unlimited. Four 8-flow pairs each UP slower 15.76–20.46%, all UP client main M4 workers >=95% in 38–39 of ~40 measured intervals; each DOWN server main also saturates. ARM Fixed6 single (-28.01%) displays client main >=95% 36/40 and server DOWN actual A4 helper73,394 jobs. x64 A4 absent due only one physical core per endpoint, yet 8-flow direction imbalance persists. This localizes a substantial pressure asymmetry to client-side sender main owner/service cost under actual unlimited-line conditions, independent of external rate. It does not isolate which operation within that main worker dominates; targeted profiling and matched experiments needed.

## Independent measured qdisc/quality and formal tail

All up/down GE0 qdisc losses0; GE20 about actual 20% imposed packet loss. Max sampled qlen6111 of262144 across directions/arms, no limit pressure; actual carried through >1Gbps in several virtual runs, clear no line shaping. `qdisc delivered` below is real closest-gate-to-40s endpoint observation, not theoretical capacity. `tail` actual extra receiver bytes after formal window. CPU cores ordered server/client; aggregate cores not enough to see busy TX owner. Core saturation entries show counts >=95% in formal sample window; exact worker per-second affinity and peak in artifacts.

| pair | active-direction wire delivered Mbps UP/DOWN | actual qdisc loss % UP/DOWN | peak qlen UP/DOWN | gateway UP p50/p99 ↔ DOWN | tail bytes UP/DOWN | process CPU cores UP ↔ DOWN | cores>=95% count UP ↔ DOWN |
|---|---:|---:|---:|---|---:|---|---|
|ARM Off 1|533.73/533.30|0.000/0.000|2436/2447|100/101 ↔ 101/102|9929922/10726678|0.465/0.843 ↔ 0.802/0.683|{} ↔ {}|
|ARM Off 8|741.58/944.02|0.000/0.000|3692/4613|115/126 ↔ 102/108|49276874/103425883|0.612/1.119 ↔ 0.995/0.845|{"cpu2":12,"cpu3":25} ↔ {"cpu0":36}|
|ARM Fixed6 1|619.66/849.89|20.055/20.063|3082/4192|101/119 ↔ 101/117|8976204/9069846|0.661/1.027 ↔ 1.096/0.859|{"cpu2":15,"cpu3":6} ↔ {"cpu0":33}|
|ARM Fixed6 8|617.88/771.68|19.939/20.016|3658/3949|133/148 ↔ 106/279|46909452/60054354|0.818/1.097 ↔ 1.042/0.960|{"cpu2":32,"cpu3":6} ↔ {"cpu0":36}|
|x64 Off 1|520.45/525.34|0.000/0.000|2394/2466|105/124 ↔ 101/102|10262069/10150666|0.535/1.079 ↔ 0.912/0.777|{"cpu2":5,"cpu3":19} ↔ {"cpu0":1}|
|x64 Off 8|468.38/623.63|0.000/0.000|2405/3188|123/130 ↔ 102/109|47520731/99903996|0.584/1.126 ↔ 0.991/0.792|{"cpu2":12,"cpu3":21} ↔ {"cpu0":34}|
|x64 Fixed6 1|957.84/952.56|20.014/20.019|4533/4548|100/123 ↔ 101/117|13207194/14065741|0.538/0.921 ↔ 0.764/0.575|{} ↔ {}|
|x64 Fixed6 8|1009.70/1217.50|20.061/20.014|5389/6111|122/150 ↔ 104/128|51403212/82730908|0.722/1.096 ↔ 1.016/0.840|{"cpu1":11,"cpu3":11} ↔ {"cpu0":38}|

All UDP loss <=0.221%, gateway successes39–40/40. Default sparse lazy activation in 8-flow UP cases20/21/135/174, plus two in x64 Off single UP; other single and all DOWN0. All attempts/evictions/refused0 for single sparse UDP stream, map_consistent and invariant_errors0. No claim multi-UDP fairness here. Fixed6 upload client planned/copied: ARM single 1,502,418/1,500,350; ARM8 1,531,414/1,527,053; x64 single 2,310,531/2,309,524; x64 8 2,470,403/2,466,112; pressure_jobs0; same FEC grade, rare actual overdue repair. All genuine traffic delivered with strict integrity.

Raw evidence artifacts: ARM Off1 17885267368; ARM Off8 17884468449; ARM Fixed1 17885108728; ARM Fixed8 17884678011; x64 Off1 17883979582; x64 Off8 17885845015; x64 Fixed1 17885192988; x64 Fixed8 17885246979. Each raw ZIP contains exact frozen manifest/hash, actual all-namespace qdisc configurations, per-core CPU and per-thread affinity/worker sample, gate times, per-stream receiver and app logs, direction result JSON and native STOP records. No rate-limited experiments or default behavior modifications.
