# H3241 unrestricted client upload stage profile

UTC 2026-12-26. User's goal unrestricted upload/download before bandwidth shaping. Single new diagnostic pair only, **no product change or rebuild**. Exact H3232 product `2cff6e1bad8ea9f6956af0410e0eea39d8885577`, previously successful Linux artifact17885035744 from build run51878403115. Fixture-only `f3404ddca882626ddb26e78116e1c5ee6cd025de`, branch `experiment/h3241-unlimited-stage-profile`. [51881687486](https://github.com/lly8666/wbd-next/actions/runs/51881687486) job160402256720 **SUCCESS**. Raw original ZIP artifact17886172089.

## Actual business and scope

One x64 same-runner DOWN-first/UP crossed pair, Normal Off, 8 TCP, 2Mbps UDP + real tunnel gateway ping10.66.0.1, 100ms RTT, GE0, outer netem delay only, no shaping rate/tbf, queue262144, original product BBR retained, no application cap or manual gate. Both roles explicitly `WBD_M0_STAGE_PROBE=1`; frozen product manifest and SHA256 verified, only two fixture paths differ. Independent physical SMT groups server[0,1], client[2,3]; no actual independent A4 helper, pin0 on both. Both actual business arms exact bytes/SHA/EOF without errors, owned Stop, offered UDP and receiver socket qualified, UDP loss0. Qdisc losses0 both directions, max queue sampled4133/262144. Formal UP/DOWN actual TCP 595.852/691.376Mbps (paired −13.82%); full-tail49,750,745/83,636,953 bytes excluded from formal window. Actual active-direction qdisc delivered 657.37/805.93M; gateway ping40/40 vs38/40. Client upload TX main avg98.02%, 39/40 >=95%; server download TX main avg96.11%,35/40 >=95. Product CPU cores server/client UP .542/1.118, DOWN .997/.859. Do not compare these absolute probe-enabled values against H3234 other hosts or uninstrumented baseline.

## Sampling method and limitations

Existing source `v4_embedded_go.rs:6271–6326` stage_probe deterministic one sample per block32 calls, rotates phase. Each live and stop snapshot contains exact total call/input/output and sample count/input, summed **sampled** CPU and wall, actual main worker CLOCK_THREAD_CPUTIME_ID delta. Fixture clock map ties gate monotonic to wall (map span <1.2µs). For each TX worker use nearest live snapshot before/after 40s gate (start within −0.334s, end within −0.152…−0.205s), subtract counters. Expanded CPU estimate per stage = sampled_cpu_ns × actual_calls / samples, normalized by actually accepted driver records. This is sampling estimate not exact flame graph and includes measurement overhead/extrapolation; unequal call-cost distributions may bias sums. TxSeal inclusive includes FecSource/FecDue in Fixed mode; this Off run has neither, no double counting. StageOutput includes original M1 slab allocate/copied payload staging (RAII scope outputs0) but does not cover all upstream Local TCP state/packet buffer construction/Local publish. Queue scope measures dequeue including failed poll; Middle and Service are distinct original owner calls, Receipt/OwnerFlush independent. Do not equate residual with any one operation.

## Main saturated source sender TX: formal-window estimates

UP client TX actual CPU39.2505s /40.1819s snapshot interval, 2,274,077 driver-accepted M4 records, 2,979,257,639 actual formal TCP bytes. DOWN server TX actual CPU38.4932s /40.1698s, 2,777,232 driver-accepted M4 records, 3,456,879,911 actual formal TCP bytes. Driver counters exclude separate non-driver scopes, not whole physical line; actual qdisc independently measured. Actual main TX CPU **17.260/13.860µs per accepted M4 record (+24.5%)**, 14.146/11.956 CPU-s per actual delivered TCP GiB (+18.3%).

| stage | UP calls/samples | DOWN calls/samples | UP inputs/sample_inputs | DOWN inputs/sample_inputs | expanded CPU s UP/DOWN | expanded CPU µs/accepted M4 record UP/DOWN |
|---|---:|---:|---:|---:|---:|---:|
|queue|2507520/78360|360784/11274|2507520/78360|360784/11274|4.500 / 0.627|1.979 / 0.226|
|middle|229010/7156|287813/8993|229010/7156|287813/8993|1.320 / 3.712|0.580 / 1.337|
|service|80335/2510|31481/984|0/0|0/0|1.320 / 12.504|0.580 / 4.502|
|owner_flush|80650/2521|92826/2900|0/0|0/0|0.093 / 0.228|0.041 / 0.082|
|stage_output|2222180/69443|2725352/85167|2222180/69443|2725352/85167|4.014 / 5.477|1.765 / 1.972|
|tx_seal_inclusive|79217/2475|89806/2806|2274074/70949|2777229/86808|4.846 / 6.085|2.131 / 2.191|
|tx_driver|79217/2475|89806/2806|2274077/70949|2777232/86808|8.497 / 10.815|3.737 / 3.894|
|tx_settle|79217/2475|89806/2806|2274077/70949|2777232/86808|2.104 / 2.689|0.925 / 0.968|
|receipt|79217/2475|89806/2806|2222145/69326|2725307/85213|0.754 / 1.114|0.332 / 0.401|
|repair|80650/2521|92826/2900|0/0|0/0|0.312 / 0.335|0.137 / 0.121|

Driver samples/inputs ≈3.12% in both arms; queue and stage-output one-item samples similarly ~3.125%. M4 driver ~3.74/3.89µs/accepted record, seal2.13/2.19, settle0.93/0.97, stage output1.76/1.97: **no evidence of worse UP per-record cost** in these measured scopes. UP queue estimate4.50s vs DOWN0.63s; equivalent ~1.79/1.74µs per queue call, not slower implementation per call. Actual queue successful outputs UP2,504,665 vs DOWN339,722; subtract observed serial Middle calls229,010/287,813 gives approximate non-Middle queue deliveries2,275,655/51,909, the latter roughly the 2Mbps UDP offer52k. This is direct sender-path structural difference: client UP consumes per-packet Local/TUN data through queue and state, server DOWN generates much more from origin socket service. UP 2,507,520 queue calls vs DOWN360,784, ~6.95×; per accepted M4 record dequeue estimate1.98µs vs0.23µs. Same issue even with no outer shaping or GE loss.

## Do not turn extrapolated residual into exact component costs

| arm/role | formal snapshot span s | actual formal TX CPU s | summed expanded measured scopes s | arithmetic residual s | actual STOP TX CPU s | STOP sum estimate s | STOP residual s |
|---|---:|---:|---:|---:|---:|---:|---:|
|up client TX|40.182|39.251|27.759|11.492|40.068|28.312|11.756|
|up server TX|40.142|13.812|19.538|-5.726|14.151|20.005|-5.854|
|down client TX|40.120|22.919|23.557|-0.638|23.450|24.097|-0.647|
|down server TX|40.170|38.493|43.585|-5.091|39.287|44.493|-5.205|

UP client nominal residual11.492s (29.28%) contains uninstrumented Local state/packet construction/publish/turn scheduler and sampling estimation error. Other TX paths exhibit **negative residual** (e.g. DOWN server −5.091s/−13.23%, UP server −5.726s/−41.46%), even though TxSeal subscopes not duplicated. Therefore no precise additive breakdown or exact Local cost, and no comparing residuals as if they were exclusive. Expanded per-stage comparisons with large consistent input sample populations are directional clues, not exact causal cost attribution. Service0 inputs/limited sampled calls and heterogenous output counts are particularly uncertain. The robust evidence is per-record main TX actual CPU, actual call/record counts, similar per-sampled-record driver/seal/stage costs, and extra local per-packet ingress turns. Continue targeting Local data ingress batching and safe owner-state/COPY publication path; do not prematurely replace AES or M4 based on these results. No additional pair or external rate experiment.
