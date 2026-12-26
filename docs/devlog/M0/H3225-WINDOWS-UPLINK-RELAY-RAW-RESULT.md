# H3225 Windows Normal uplink relay-admission experiment

**Status: scoped explicit opt-in evidence, not a default.** Product source `92fad807804924cb704aaa59643b6dfa54a52775`, branch `experiment/h3225-win-admission`. The original H3220 whole-stage gate is not selected. New opt-in `WBD_H3225_UPLINK_WIRE_MBIT=45`; absent/invalid/zero leaves legacy behavior. No FEC grade, authentication, MSS, source capacity, flow protocol or existing advertised credit is relaxed.

## Implementation

Gate only *new* local receive-ring bytes relayed into the Middle TCP send buffer, with a single session credit shared across ClientOwner local input, Middle input, and deadline service. Bytes not relayed stay in the original receive ring, not a new queue. Local and Middle receive, ACK/control, due existing data/repair, FIN after buffered bytes drain, and non-TCP TUN source processing retain their original paths. A blocked relay has bounded 2ms eligibility retry; the prior H3220 stage/TUN-event gate is not used for this candidate. Actual outer accepted-copy accounting remains separate from the conservative prospective business-payload forecast (Fixed gross/3, Off gross*4/5; 4ms burst with 1300B floor). Actual observed wire debt >32KiB prevents new relay grant. This is a conservative envelope, **not** exact future parity liability settlement or adaptive physical-bandwidth estimation. Existing already-advertised receive credit remains; large application-side buffering can still create tail drain.

Unit `relay_forecast_gate_and_exact_payload_settle` and existing requested Win native test families passed in build run [51876248844](https://github.com/lly8666/wbd-next/actions/runs/51876248844). Native optimized Windows DLL compiled. Initial package external HTTP503 failure, same-source retry succeeded Windows 160387257338 and Linux x64 peer 160387259246; package manifest and SHA verified by qualifiers. Original ping.exe qualification not selected (H3224 demonstrated premature Windows ping.exe exits); no claim based on those receipts.

## Qualified real raw ICMP crossed test

Raw fixture blob `de105db006ae756053dea96db4e7af02b4c4dc5f`, qualification commit `98fc411b6b8d5fbcf268b8d0c1dbe84e8465a165`, workflow [51877413703](https://github.com/lly8666/wbd-next/actions/runs/51877413703). Only the fixture was overlaid on the exact frozen Win + Linux source artifacts; both jobs qualified, four actual legs, four TCP streams per leg reliably ID-matched exact bytes and SHA/EOF, both owned Stop, UDP actual offered near 2Mbps and socket drops0. Independent routed netem up50M GE5/down250M no injected loss, RTT100ms, full Fixed6. Raw persistent bound ICMP socket strict ID/sequence/nonce/checksum, exact server TUN witness and real monotonic 900ms deadline, 40 ping while uploading.

| Host/order | Arm | TCP receive 40s Mbps | App accepted Mbps | TCP tail bytes (%total) | UDP total missing/offered | raw ping received/40, P50/P99 ms | Actual up 40s qdisc through Mbps | Combined up drops/offer, percentage | qlen median/max |
|---|---|---:|---:|---:|---:|---|---:|---|---|
| wire-first job160388533105 artifact17884491651 | OFF | 33.0803 | 47.7757 | 73,477,282 (30.76%) | 32976/52063 (63.339%) | 30, 156/172 | 48.8556 |282726/477543 (59.204%)|508/512|
| same | 45 | 13.2669 | 27.5644 | 71,487,491 (51.87%) |9/52063 (.0173%)|40,109/109|42.4289|13663/277726 (4.920%)|365/416|
| off-first job160388533292 artifact17884573192 | OFF |32.6800|47.5005|74,102,241 (31.20%)|32101/52064 (61.6568%)|29,156/531|48.7808|275803/470350 (58.638%)|508/512|
| same |45|13.3006|27.5907|71,450,201 (51.79%)|0/52064|40,110/110|42.4926|13677/277055 (4.937%)|345/420|

40s qdisc bytes from 41 one-Hz sampler endpoints (first-to-last), not entire-session totals; combined configured GE plus qdisc drops. Both directions actual traffic and original qdisc restore qualified. Downward qdisc drops0 all four; down through 5.856→2.364Mbps and 5.814→2.348Mbps. Server TUN exact request/reply 30/30→40/40 and 29/29→40/40, capture kernel drops0. Raw ON aggregate ping 80/80 vs OFF59/80. Idle raw ping wire-first OFF10/12 median94ms, ON7/12 median93ms; off-first both12/12 medians93/94ms. Do not compare unqualified one-way latency estimates.

Window TCP bytes 165,401,438→66,334,717 and 163,400,223→66,503,079. All received SHA/byte totals match explicitly identified sender streams. Per-flow total accepted OFF 53,018,624/48,824,320/79,429,632/57,606,144 vs ON 34,668,544/34,209,792/34,275,328/34,668,544; OFF 67,895,296/54,722,560/58,654,720/56,229,888 vs ON 34,668,544/34,078,720/34,930,688/34,275,328. ON per-flow maxima of receive gaps .131–.146s and .108–.196s vs OFF .481–.690s and .457–.689s. ON EOF ~77–79s vs OFF ~50–59s; tail persists and fraction increases. Application acceptance is not sustained window throughput; no separately sampled advertised-zero-window metric. Existing large local receive buffers and forecast fairness across more heterogeneous flows need additional design/test before rollout.

Full FEC grade remains:
| host | arm | Win FEC planned/generated/copied | expired_pending_jobs/expired_flight_rows/pressure_jobs | server planned/generated/copied |
|---|---|---:|---|---:|
|wire-first|OFF|324694/324694/324694|0/0/0|132294/132290/132290|
|wire-first|45|236789/236789/236789|0/0/0|92801/92791/92791|
|off-first|OFF|321224/321192/321192|2/18/0|134579/134568/134568|
|off-first|45|236042/236042/236042|0/0/0|91734/91734/91734|

ON exact relay forecast accepted payload137,822,726 and137,953,798, grants71156/71961, gated424383/391585, outstanding grant0. Actual outer copy ledger total427,370,209 and426,509,254 bytes, final debt0, old whole-stage pauses0. All four Windows XDP receive drops/truncates0, active source UDP shedding0, pending local/tunnel/Middle0, ingress full0; peer UDP socket drops0. CPU whole original Go+Rust client process sampled user+kernel; driver/system CPU not separately attributable:
| host | arm | CPU seconds / sampler span seconds | mean logical cores | CPU% one core P95 | ≥95% samples |
|---|---|---|---:|---:|---|
|wire-first|OFF|19.359/110.296|.176|37.888|1/107|
|wire-first|45|18.375/130.734|.141|27.279|1/127|
|off-first|OFF|20.953/112.172|.187|41.564|0/109|
|off-first|45|18.734/133.000|.141|27.279|1/129|

No sustained client-process CPU saturation by these samples. The actual observed outcome is a meaningful quality/throughput trade: ~59–60% lower fixed-window TCP throughput buys near-zero UDP loss and gateway latency near idle, with no FEC grade change. Source queue and upload tail are not eliminated. 45 is explicit test rate, not universal default. This is Windows Normal IPv4 Fixed6 routed evidence only; no physical NIC, live user WAN, Game, Android, broader Off/Auto or dynamic uplink estimator claims.
