# H3281 ordinary fastpath regression (two same-host x64 pairs)
Frozen baseline H3280 `0e9fa72486981273730217dc2af34055183e8489` build51921721381/artifact17902191258 and candidate `8e50ea34ecb814081940699e2db336f30029e3bd` build51922619231/artifact17902252857. Exact native artifacts verified SHA256SUMS and manifest; no rebuild, both genuine production defaults (sudo env -i and relevant native /proc environment unset). Fixture a9a81808f3915d88f0d1229f7674e86dc578f259, run [51923266870](https://github.com/lly8666/wbd-next/actions/runs/51923266870). Original H3272 historical fixture was reused with separate immutable product roots, true default selectors and window CPU/GiB accounting. Both arms each job fresh namespaces, same CPU masks, 8 real concurrent TCP streams all 40s, actual hash/EOF, independent 2Mbps UDP/192B, 80 ordinary 128B request → exact EOF → 4096B response → exact EOF short transactions, gateway Ping. RTT100ms, no rate/HTB/tbf/cake or application cap; Off GE0 vs Fixed6 GE20. Opposite source order per pair.

**Workflow conclusion failure for both jobs** because the legacy H3272 postbusiness assertion incorrectly expected client H3271 admission to be absent. H3280 and candidate both default-enable Linux Normal client and server H3271; raw native logs prove both roles START/STOP, invariant0 and consistenttrue in all four arms. This obsolete selector assertion triggered only after complete actual business, exact reports and native Stops. Do not call the Action green or rerun for normal variance. Independent posthoc raw artifact check verified all actual relevant original receipts below.

| Metric | Off GE0 base | Off GE0 candidate | Fixed6 GE20 base | Fixed6 GE20 candidate |
|---|---:|---:|---:|---:|
| Order |1|2|2|1|
| Real 40s TCP Mbps |1027.231|1013.207|347.013|352.100|
| UDP missing/52083 |0|0|54|52|
| UDP loss |0%|0%|0.10368%|0.09984%|
| UDP P99 ms |55.791|55.707|94.855|88.395|
| Ping success |40/40|40/40|40/40|40/40|
| Ping P50/P99 ms |102/106|101/106|106/119|104/122|
| Short completion within2/5/8s|80/80/80|80/80/80|80/80/80|80/80/80|
| Short P50/P99 ms|380.55/476.51|371.49/453.79|553.22/1838.95|544.70/872.62|
| Window CPU s/GiB server |9.289|9.426|27.824|27.049|
| Window CPU s/GiB client |9.360|9.585|21.173|19.352|
| Window total CPU s/GiB |18.649|19.010|48.997|46.401|
| Hottest server owner avg CPU % |94.816|94.598|94.075|94.154|
| Hottest owner intervals >=95% |35/40|35/40|35/40|35/40|
| Worker logical CPU0 avg busy % |96.467|96.078|96.143|96.262|
| CPU masks server/client |0,2 / 1,3|same|0,1 / 2,3|same|

Off job160535330585/artifact17902217398; Fixed6 job160535330944/artifact17902711323. Exact 32/32 TCP streams (eight per arm) and all flow overlap 40/40, both process Stop codes0 each arm, receiver socket drops0 all, UDP offer qualified, both shared readers joined, qdisc measured no rate and Off both drop0, Fixed6 actual bilateral GE~20%. True Fixed6 profile6 applied/requested1 pendingfalse explicit client/server readback. Native per role ACK probe absent, no manual budget stop or H3271 witness-port state, client Echo offered=served52 consistent and sparse map invariant0, reserve32 both roles. Candidate local outer cold receipt configured1460 on both peers and A1 server lease Route MTU actual native cap1389 Off/1375 Fixed6. No physical NIC extrapolation.

Off candidate client shared reader queue_full_drops124 vs baseline0 under high pressure; actual UDP loss0, all exact TCP and all short transactions completed. H3271 live client early30964→54698, server1139228→1194722 in Off; load varies. Fixed6 client early116→0, server312260→276687; shared reader drops0 both. No invariant errors. Do not causal-attribute transient queue counters to the MTU patch without repeated controlled evidence.

On same hosts Off throughput −1.36%, window CPU/GiB +1.94%; Fixed6 throughput +1.47%, CPU/GiB −5.30%. Both server TX workers sustained near saturation (35/40 intervals≥95%, actual core ~96% busy), so tiny throughput differences should not be interpreted as isolated patch effects or scalable gains. The two measured ordinary fastpath scenarios do not reveal significant regressions in TCP, UDP, gateway, short transaction completion or process efficiency; they are not exhaustive throughput/latency proof. No extra runs.
