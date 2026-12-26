# H3263: Windows Normal Fixed6 multi-RTT adaptive relay (not selected)

UTC 2026-12-26. Independent branch `experiment/h3263-win-adaptive-relay`, product exact `1202b71cab2029964be643e5d3e3e12933c2bfa3` on H3262 experimental source (six Rust files vs known original1769, no format/auth/FEC/ACK policy changes), env `WBD_H3263_ADAPTIVE_RELAY=1` cold opt-in only authenticated Windows Normal Fixed6. Original central branch/production default untouched. Build [51896760295](https://github.com/lly8666/wbd-next/actions/runs/51896760295) SUCCESS; three new controller state unit tests (multi-RTT trend/retreat/exact credit; healthy/app-limited/idle/rotation fail-open; gradual clear probe+headroom) PASS, existing native family tests and GUI468 checks PASS. Experimental portable artifact17892296889 SHA256 `5c7fdcc0c49fdcca97582bbf0f2057010a41120c0e6a5afc5a361509803e21ac`, not a release. Linux peer original1769 artifact reused. Qualification fixture-only source `40825ff5b0b522537f9846461e7eed43034b949e`, actual [51896889667](https://github.com/lly8666/wbd-next/actions/runs/51896889667) **5/5 independent paired jobs, 10/10 real business legs PASS**.

## Candidate rationale and scope

H3262 original raw 10s receiver TCP windows rep1–4 adaptive [251,274,266,279]/[341,384,366,362]/[258,286,274,274]/[238,260,264,255]Mbps; corresponding route delivered Mbps [557,576,573,593]/[794,809,765,794]/[583,604,572,586]/[506,554,549,551]. Even late window load usually remained high; H3259's successful pressure arm is ~190–196M payload/~400M route delivered in those different runners. H3262 only had STOP extrema, not per-event timestamp; single-window initial ACK burst and initial-floor inference was a hypothesis, not proven.

H3263 keeps old grant/settle architecture; only Local→Middle new TCP payload. Bounded 4×~250ms rolling confirmed unique cumulative Middle ACKed payload delta over actual elapsed ≥1s; require non-app-limited entry with sustained demand, actual in-flight and elevated SRTT−minRTT (threshold max25ms/minRTT/4, ≥50% eligible ACKed bytes) across3 consecutive samples. First target72% 1s confirmed trend. While pressure persists, every two samples retreat20% when excess≥50ms, else10%, also bounded by recent one-second ACK trend; floor512KiB/s independent of first estimate. Genuine queued Local/Middle backlog + ACK/RTT may supplement app-limited evidence only while active; missing signal holds briefly then small probes and 8-window fail-open, no demand releases immediately. Clear policy additive probe6.25% once per four clear windows, release after16 clear plus observed target headroom. Same 4ms token balance/32KiB max grant, actual consumed settlement; no socket source throttling, no external rate token, no change FEC/UDP/ICMP/ACK/retransmission/repair or queue. Stop clears credit/rotation reset. Limited numeric first seven/last one events emitted only at Stop; no per-flow or per-packet diagnostic logging. Unit verifies state and exact grant; actual no rotation in this business run.

## Qualification and business outcome

Windows real Wintun/WinXDP routed WSL Linux peer, 4 bulk TCP exact SHA/EOF, 2Mbps 192B UDP actual sequence/offer, persistent raw ICMP40×900ms monotonic deadlines, two-way netem50ms GE20 with **no external rate on either direction**, original full Fixed6. Paired fresh UP off→adaptive same host/binary/mode; no manual gate and all other opt-ins old default. Four jobs use unbounded app bulk. Fifth explicitly low offered app load:4 TCP×12Mbps, actual aggregate app accepted offer48.0248Mbps both arms, not outer WAN rate shaping. Genuine low-pressure criterion actual app offer43.2–52.8M, UDP≤0.5%, Ping40/40 p50≤115; satisfied in that pair. Pressure tag for unlimited bulk baseline UDP>1% or ping p50>150.

| rep / baseline tag | formal TCP Mbps off→adaptive | UDP missing/offered (loss %) | ping success/40; p50/95/99 ms off→adaptive |
|---|---|---|---|
|1 pressure|373.125→288.307 (-22.73%)|1350/52064 (2.593%)→592/52064 (1.137%)|39→40;125/219/250→109/140/140|
|2 pressure|361.993→269.708 (-25.49%)|1804/52064 (3.465%)→123/52063 (0.236%)|37→40;141/219/235→109/156/172|
|3 pressure|349.994→251.711 (-28.08%)|2929/52063 (5.626%)→353/52063 (0.678%)|39→39;203/250/250→109/156/171|
|4 **healthy unlimited**|166.321→137.849 (-17.12%)|78/52064 (0.150%)→40/52063 (0.077%)|40→40;109/125/125→109/125/141|
|5 **qualified healthy offered48M**|47.972→47.957 (-0.03%)|59/52063 (0.113%)→66/52063 (0.127%)|40→40;109/125/141→109/109/125|

Pressure three: missing6083→1068 (−82.44%), p50 all109, p99 all improves, gateway119/120 vs115/120; TCP loses22.7–28.1%. Rep1 and rep3 still miss ≤0.5% UDP target. Rep4 baseline is healthy despite fully unrestricted demand; adaptive falsely triggered and reduced bulk by17%, p99 worsens. Rep5 health offered pair never gated and preserved delivery. This one health case cannot erase rep4. No same-host DOWN or physical NIC claim. Not sufficient for selection.

## Actual gate and first/last events

| rep | sample/valid/pressure | entered/released | target min–max payload Mbps | actual accepted credit bytes | grants/gated | retreat/probes |
|---|---|---|---|---|---|---|
|1|270/174/38|6/6|122.6–356.7|776856834|357104/201054|1/23|
|2|269/166/31|4/4|92.7–393.8|1121715956|487197/197060|2/22|
|3|272/168/35|4/4|156.3–304.0|966527326|466390/184044|5/27|
|4|287/176/35|2/2|75.6–171.2|668974948|353074/176750|9/29|
|5|252/1/0|0/0|0|0|0/0|0/0|

All active=false and outstanding=0 at Stop. Fallback samples0/0/1/0/0. No rotation. Event tuples kind, sample index, rate B/s, trend B/s, excess µs are relative owner sample index, not synchronized business time. Rep1 first entry(109,29201842,40558114,111648); probes114/118/122/126; clear release130; re-entry140 at38112106 from52933481 trend. Rep2 first(97,11585980,16091639,51657), probes101/105/109, clear release113, reentry127 at22342399. Rep3 first(100,24426376,33925523,136268), strong retreat102 to19541100, probes107/111/115/119/123. Rep4 false trigger first(112,11804788,16395540,85229), strong retreat114 to9443830, probes118/122/126/130, clear release133. Final visible event all idle4 except health none; first/last summary intentionally omits intermediate events. Repeated entry and clear release in rep1/2/4 is first actual evidence that demand-period clearing can re-enable overload; not proven for every entry. Health rep4 false-positive is genuine despite backlog/delay evidence; max RTT excess106ms doesn't imply bad ordinary QoS.

H3263 adaptive receiver TCP per10s rep1–4 [295,278,296,284]/[181,260,280,358]/[213,281,254,259]/[115,146,143,148] Mbps; p50 ping per10s [117,109,109,109]/[109,109,109,109]/[109,102,109,109]/[109,109,109,109]. Rep2 actual bulk recovery late is material, but repeated release and false trigger make this controller inadequate.

## Real FEC/CPU/route capture boundaries and integrity

All 20 raw client/server logs literal TCP_INFO and PROBE_COST absent, all UDP app socket drops/bad/duplicates/outside0, Win active UDP drops0/parse0/pending0, native XDP published exactly completed and RX drops0, native driver credit_limited0. Full Fixed6 confirmed both native endpoints every leg; no grade or repair policy change. Outer qdisc~20% actual injected drops; route and AF count different boundaries (clean/control/Stop jitter ~±1000). Gap does not identify exact lost packet cause or unique TCP loss.

| rep | whole route UP delivered/injected drops off→adaptive | AF_PACKET packets/kernel drops off→adaptive | server Middle refused off→adaptive | Windows entire-process CPU seconds; peak one-core % |
|---|---|---|---|---|
|1|3153825/789418→2451244/610182|3068570/0→2410265/671|175287→77070|25.906→22.781;73.89→71.23|
|2|3069274/768501→2188710/545083|2963999/0→2177763/730|164913→32926|24.984→21.906;71.16→72.75|
|3|2651463/661491→2012564/502822|2576971/0→1997357/74|8069→1314|28.078→26.453;78.81→80.32|
|4|1553335/385692→1220829/304203|1551577/0→1221566/0|100974→9719|25.641→26.422;66.68→69.71|
|5|439878/110832→441796/111419|440682/0→442648/0|0→0|3.859→3.844;24.25→25.76|

Pressure baseline whole route−AF gap85255/105275/74492→40979/10947/15207, substantial improvement but not eliminated; AF socket capture drops increase modestly. Healthy unlimited gap1758→−737; health offered −804→−852. These small signed offsets are scope differences, not physical negative loss. CPU is Go+Rust process lifecycle, excludes driver/kernel outside process; no core-only CPU/GiB causality. RX-only UDP interarrival P99 off18.27/18.71/18.67/15.41/15.65→15.87/15.89/16.21/15.27/15.61ms. Absolute cross-OS one-way UDP timestamps unqualified.

| rep | client Fixed6 planned/copied off→adaptive | server reverse Fixed6 planned/copied off→adaptive | server reverse expired jobs/flight rows off→adaptive |
|---|---|---|---|
|1|2213382/2213367→1696449/1696449|274980/271414→337683/335308|130/966→90/575|
|2|2160456/2160447→1508343/1508282|245664/242641→316595/314065|94/1153→79/955|
|3|1944629/1944629→1398047/1398047|245628/245020→324792/324667|8/448→0/125|
|4|1063608/1063608→832201/832201|226544/215516→220604/217502|178/7468→45/2202|
|5|295968/295968→297733/297733|77925/77844→74061/73873|0/81→0/188|

No pressure_jobs in either direction; occasional expiry remains. Artifacts rep1 17892436370, rep2 17892840556, rep3 17891753055, rep4 17892955057, healthy offered rep5 17892397836.

## Read-only next-signal assessment, no new code or run

- Strict business progress: authenticated Middle ACK then `Conn::on_ack` `send_buf.acknowledge` / cumulative `stats.bytes_acked` (conn.rs around3975–4037), not outer FakeTCP ACK. Current RACK scoreboard cached `admitted_pipe()`, native pending, `lost_bytes`, `sacked_bytes` (scoreboard.rs322–349) are low-cost O(1). Actual admitted pipe is a better sample than the previous inflight estimate including not-yet-admitted native pending.
- True new SACK without cumulative advancement can prove received tail beyond head hole (`recovery_sack_progress` set conn.rs4109). It is consumed/reset in recovery; None is not evidence no progress. Current SACK occupancy is not cumulative unique bytes; reneging clears SACKs (scoreboard1124, conn5971), repeated SACK may count again. RACK lost is a sender's inference, not known permanent loss.
- `stats.bytes_retrans/total_retrans` increment at retransmit generation (conn5041–45), not actual M4 copy nor unique loss; aggressive recovery, DSACK/undo, reordered/FEC late arrival can cause spurious repeats. RTO timeouts can include zero-window probes and handshake (conn5916), exclude those in any future sampling; receiver advertised `snd_wnd` is real authenticated leg signal, but pre-state-machine drop can leave window open.
- Multi-RTT strict ACK progress + current fresh SACK progress, actual admitted pipe and native debt, retrans generation/RTO deltas, RTT-sample freshness, peer window and actual backlog could help distinguish high delay with continued delivery vs severe transport stall. If fresh cum/SACK continue and rwnd stays open, elevated RTT alone should not authorize cap. If actual demand/inflight plus several RTTs with neither progress nor rwnd, transport impairment is more credible. **No existing source-side scalar proves physical/local receiver overload versus FEC batching/GE/reordering, or user-facing short/UDP quality.** Healthy unlimited rep4 already had100974 server Middle refusals before adaptive while UDP0.15% and p50109; bulk-recovery pressure itself is not ordinary QoS failure. An outer FakeTCP ACK can abandon gaps and is not crypto delivery proof. No new wire control field or default from this read-only assessment.

Decision **do not select H3263; no central merge/default, no new test**. H3259 supports lowering bulk when truly overloaded, and H3263 reduces p50 and loss, but precise pressure discrimination and release behavior remain insufficient. Two residual pressure UDP results >0.5%, a genuinely healthy unshaped example suffers −17.1% throughput, so explicit goals not fully met. Separate low offered healthy case passed zero activation only for its condition.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Independent opt-in Windows Fixed6 H3263 experiment, one native build and five paired real no-rate tests; improved ordinary QoS but mis-triggered healthy bulk and missed UDP threshold, rejected for default; no central product or wire change."}
```
