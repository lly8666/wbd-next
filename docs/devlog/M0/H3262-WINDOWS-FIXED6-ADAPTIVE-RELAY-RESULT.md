# H3262: Windows Normal Fixed6 adaptive new-TCP-payload experiment (rejected)

UTC 2026-12-26. Independent branch `experiment/h3262-win-adaptive-relay`, product candidate `e790a52424e360d79e0c68ccfef2974787814712` (six Rust files only vs original1769, no wire format/auth/FEC/control change; default OFF). Windows exact [51892968714](https://github.com/lly8666/wbd-next/actions/runs/51892968714) native build/package PASS; new state tests `h3262_enter_retreat_recover_exact_credit`, `h3262_no_ack_app_limited_idle_rotation_fail_open` passed (wire-budget module7/7), ordinary native family tests and GUI468 checks PASS. Artifact17891046464 SHA256 `67bb24e5597bc074684fba43b1b1c893c118c641e2efb1c4fd350b86521c399a` experimental/not delivered. Immutable Linux peer1769 from original [51883279232](https://github.com/lly8666/wbd-next/actions/runs/51883279232). Fixture-only workflow exact `3856e31e30e4e3d3d6aebfb5794d900cbc3d87ac`, real run [51893062977](https://github.com/lly8666/wbd-next/actions/runs/51893062977) **4/4 independent samehost pairs; 8/8 actual business legs PASS**.

## Method and actual policy

Same H3259 fresh routed Windows/WSL Normal Fixed6 test: 4 independent unshaped bulk TCP, exact bytes/SHA/EOF and both owned Stop, 2Mbps 192B UDP actual sequence/offer qualification, raw gateway ICMP 40×monotonic900ms, symmetric netem50ms+GE20 both directions, zero external rate/app cap. Both arms same new Windows binary (adaptive env0 vs1) and original Linux server binary. No manual wire budget, no global TUN source pause, existing native repair/ACK/control/retransmission/UDP/ICMP unchanged. Actual authenticated Fixed profile6 cold guard, Windows Normal only. Scope is experiment; not Android/Game/Auto/Off/server. No static outer rate target or hidden FEC downgrade.

Once per existing owner turn with at least250ms elapsed, maximum64 live flow numeric snapshots (no per-flow probe/serialization): actual strict cumulative Middle ACKed unique payload delta, current local readable and Middle send pending/in-flight, measured SRTT and actual RACK minRTT, latest non-app-limited delivery-rate marker. Require genuine demand plus at least4MSS in-flight; high delay >max(25ms,minRTT/4) for at least half eligible ACKed bytes and three valid consecutive samples. Initial payload target85% of last observed aggregate ACKed rate; multiplicative10% retreat each additional three pressure samples, floor max(initial target/3,512KiB/s). On valid low pressure additive probe ~8.3% per window, clear after8; no demand immediately releases, insufficient/ACK-less/app-limited 3 windows fail-open (2 initial probe increases). Only new Local→Middle TCP payload uses the old shared credit contract, 4ms token bucket, max32KiB each grant, actual consumed settlement; original 2ms deferred drive. Stop clears owner credit; rotation resets, no actual rotation in this fixture. No added timer/queue, no standalone telemetry log. All raw sixteen endpoint logs checked literal TCP_INFO/PROBE_COST zero.

## Paired results

Predefined pressure tag baseline UDP>1% or ping p50>150ms. **All four baselines pressured; no healthy-runner control evidence.** Actual receiver TCP within formal40s (excludes drain/tail), actual UDP unique receiver, payload exact.

| rep | TCP Mbps off→adaptive | missing / actual offered, UDP loss off→adaptive | ping successes; p50/95/99 ms off→adaptive | actual entered/released; credit accepted bytes |
|---|---|---|---|---|
|1|284.088→267.571 (-5.81%)|2427/52064 (4.662%)→1468/52063 (2.820%)|40→38;203/250/266→140/219/234|1/1;1383456323|
|2|451.934→363.406 (-19.59%)|2633/52063 (5.057%)→768/52063 (1.475%)|37→38;156/203/234→141/250/266|1/1;1515888398|
|3|289.016→273.078 (-5.51%)|3892/52063 (7.476%)→2095/52063 (4.024%)|35→39;250/391/594→172/281/297|2/2;1266315428|
|4|270.314→254.461 (-5.86%)|1725/52063 (3.313%)→769/52064 (1.477%)|39→40;219/282/313→141/219/235|1/1;1321267386|

Total missing10677→5100 (−52.23%), total gateway success151/160→155/160 (rep1 worse, rep2 P99 worse). Every p50 improves but remains140–172ms, every UDP loss improves but remains1.475–4.024%. This is not normal downlink QoS (~109ms and0.2–0.3% previously observed) nor H3259 static diagnostic best result (~109ms, ≤0.117% for 3 pressure pairs). Adaptive retains greater UP throughput, roughly80.4–94.5% baseline, but does not meet actual QoS target. No same-host DOWN or healthy control included in this round, so cannot claim default health/no-gate behavior or causal cross-runner comparison.

| rep | samples/valid/pressure; no_signal/no_demand | target min–max payload Mbps | total strict ack delta | grants/gated | max elevated RTT excess ms |
|---|---|---:|---:|---|---:|
|1|308/160/126;9/139|221.2–394.2|1418002934|356647/11869|542.341|
|2|281/145/105;20/116|336.8–858.4|1908867590|179469/575|100.259|
|3|302/148/123;19/135|230.7–522.0|1461649926|273601/6568|234.980|
|4|316/162/122;7/147|197.7–388.2|1352270342|362434/12838|158.129|

All active=false and outstanding0 at Stop, real entry/exit and nonzero consumed grants witnessed. `released` counts may include idle/business drain, not proof of sustained-load recovery. No live epoch rotation. Total strict ACK delta includes sampled live flow unique cumulative progress only, does not reconstruct retired flow missing counter intervals. Latest rate flag and RTT estimates are valid only in this narrow context; not one-way path measurements.

## Source, real route, AF_PACKET, FEC and CPU evidence

Actual Win source UDP drops0, source pending0, TCP ingress-full/parse0 all, XDP published exactly completed, credit-limited0 and RX dropped0, AF destination app UDP socket drops0/duplicates0/bad0/outside0. Whole route and AF counters live at differing boundaries (clean/control/Stop), not unique packet accounting; gaps remain substantial even after this partial intervention.

| rep | whole qdisc UP delivered pkts / injected drops off→adaptive | AF_PACKET packets / drops off→adaptive | server Middle refusals off→adaptive | Windows lifecycle CPU seconds; peak one logical core % |
|---|---|---|---|---|
|1|2309654/573186→2159596/540410|2163572/0→2061691/0|6521→1488|33.078→33.500;89.54→88.05|
|2|3865219/969999→2873659/717295|3482486/4603→2774757/0|95155→40684|34.438→27.344;93.96→81.84|
|3|2264144/565433→2192321/549431|2148410/0→2092167/0|4659→2031|35.031→34.328;94.02→94.02|
|4|2160640/537995→2032813/507796|2070926/0→1978126/0|11627→3091|32.766→32.969;89.42→85.06|

UP qdisc actual loss ratios approximately20% unchanged; route→AF gap off146082/382733/115734/89714, adaptive97905/98902/100154/54687. No physical NIC/driver CPU instrumentation; CPU covers entire Windows process lifecycle (not formal-window CPU/GiB or disjoint Go/Rust/driver). Single thread peak CPU seconds per ~1s off0.922/0.953/0.953/0.906, adaptive0.906/0.813/0.938/0.906. RX-only UDP interarrival p99 ms off18.46/18.67/18.82/18.11→17.76/18.45/18.02/17.58. No synchronized Windows/Linux UDP one-way clock claim.

| rep | Win full grade FEC planned/copied off→adaptive | reverse server FEC planned/copied off→adaptive |
|---|---|---|
|1|1622041/1622003→1492518/1492506|212799/211832→244743/243719|
|2|2679604/2679541→1987460/1987092|287497/286255→295626/288780|
|3|1704812/1704812→1564272/1564108|209553/208911→225419/224353|
|4|1533080/1533076→1403863/1403837|218235/217364→260407/258368|

Actual Fixed6 unchanged. FEC pressure_jobs=0 all. Some repair expiry still happens (not grade reduction); server reverse rep2 expiry can worsen (jobs25→199, flight rows742→2932). Artifact IDs rep1 17890813597, rep2 17890668169, rep3 17891066856, rep4 17890763204, each exact raw native logs, hashes, qdisc, CPU, PID/Stop.

## Decision

**Reject this version for default, no central merge, no new adaptive or static-rate tests in this turn.** H3259 independent controlled pressure evidence proved bulk reduction CAN restore QoS; H3262 shows aggregate ACK/RTT signal responds, real credit is consumed and released, but controller is too weak to reach target. The observed target maxima394–858Mbps and minima198–337Mbps compared to the ~190–200Mbps useful diagnostic region suggest short ACK-burst estimates can overestimate sustainable rate, and first-estimate-relative floor plus 10%/750ms retreat may prevent adequate early pressure relief. This is a reasoned hypothesis from aggregate extrema, not proof of initial target/time sequence (we intentionally do not log per-sample/flow). A next candidate, if explicitly commissioned, should first improve measured multi-RTT ACK estimation and bounded faster retreat/floor, verify actual healthy no-gate and real recovery during demand. No current recommendation for fixed600 or H3262 default, and no policy/FEC/auth downgrade.
