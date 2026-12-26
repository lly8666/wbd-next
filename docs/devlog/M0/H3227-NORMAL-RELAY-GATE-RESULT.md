# H3227 — Normal client bounded relay admission experiment (Linux)

Experimental branch `experiment/h3227-linux-gate`, exact product/fixture source `8e8425a4bd7d1f6855e546be3f4e7cf6d9813d51`. [Actions 51876977897](https://github.com/lly8666/wbd-next/actions/runs/51876977897). No default, release package, main promotion or physical customer device change. User's goal is smooth concurrent upload, not maximum speed test number.

## Scope and implementation

- Actual accepted/uncertain L3 ledger from H3227 logical session observer. Reuses shared H3225 ClientOwner/ClientFlow local receive -> Middle **new payload** credit. Does not pause the entire TUN source path, revoke committed receive-window credit, drop TCP, or gate established ACK/FIN/repair/control/ICMP/UDP. Existing queue capacities and FEC grades unchanged.
- Explicit opt-in `WBD_H3227_UPLINK_WIRE_MBIT` in Linux/Android Normal Fixed6/Off dual native client only; no Game/Auto admission gating. Gate remains with the logical owner across same-mode generation. Mode transfer to Game clears credit, since actual future multi-lane/parity obligations are not yet managed.
- Separate conservative prospective relay payload envelope (Fixed gross/3, Off gross*4/5) vs actual accepted/uncertain L3 byte accounting; current code is **not** exact future FEC liability accounting. Actual wire debt bound informs new payload grant; previously committed FEC/ACK/control goes through existing path. No static global cap selection, no adaptive estimator claim. Only Fixed6 Linux real traffic tested in this run; Android build/real phone gate qualification and Off-mode business remain separate.

## Actual same-runner crossed pairs

Two Linux architecture builds PASS. Four independent same-runner alternating pairs, **8/8 actual business arms**: upstream 50Mbps/downstream250Mbps, RTT100ms, GE20 or GE5 both paths, unchanged full Fixed6, 4 unlimited TCP flows upload + 2Mbps 192-byte independent UDP + actual tunnel gateway 10.66.0.1 ping. Both arms use actual wire observer. ON45Mbps gate vs OFF. Exact per-flow bytes and SHA/EOF/zero errors, all 40 seconds each of four flows active, qualified actual UDP offer + receive socket drop0, both owned Stop, client-only unique ledger, gate positive accepted/grant/blocked witness. Actual per-flow throughput measured only over formal 40-second window; tail excluded.

| arch/GE | formal TCP Mbps OFF→ON | UDP loss OFF→ON | Ping received/40 OFF→ON | p50/p99 ms OFF→ON | actual formal-window up tc delivered Mbps* OFF→ON | actual formal-window combined drop* OFF→ON |
|---|---:|---:|---|---|---:|---:|
| x64 GE20 |27.943→12.700|8.187→0.250%|34→40|140/157→104/133|48.64→35.99|49.38→20.31%|
| ARM GE20 |28.093→12.714|8.761→0.244%|36→40|142/157→103/129|48.72→36.08|49.73→20.26%|
| x64 GE5 |30.219→13.514|4.034→0%|35→40|140/159→102/113|48.55→43.08|51.37→4.92%|
| ARM GE5 |30.876→13.471|5.270→0%|35→40|142/440→102/117|48.69→42.91|53.16→5.09%|

*Actual independent router qdisc sample closest to gate and gate+40s, intervals40.29–40.50s, contains link-injected GE plus any queue overflow. Delivered throughput does not equal gross offered bytes; rough gross correction by imposed loss puts ON near45Mbps (not exact byte inference because loss depends on packet length). These actual qdisc rates are not total logical-lifetime ledger bytes divided by test window. Actual loaded UDP after tunnel FEC remains ≥99.75% received; four/4 ON gateway 40/40. Physical qdisc loss approaches intentionally injected GE rather than OFF queue overflow. No CPU saturation: product client ON0.15–0.21 core, server0.14–0.18 core; full runner CPU evidence in artifacts.

| arch/GE | app accepted TCP (total bytes /40s), OFF→ON Mbps | UDP/flow formal TCP stability ON | tail bytes (OFF→ON) | actual test elapsed OFF→ON seconds | all-product CPU seconds/GiB OFF→ON |
|---|---:|---|---:|---:|---:|
| x64 GE20 |33.869→18.062|3.157–3.196 M each, max gap0.25s|29631239→26807219|48.28→54.89|113.61→169.81|
| ARM GE20 |34.079→18.075|3.148–3.209 M each, max gap0.25s|29927453→26806565|49.25→55.00|145.28→204.58|
| x64 GE5 |36.241→18.848|3.298–3.468 M each, max gap0.21s|30110604→26669630|48.04→54.67|121.33→193.55|
| ARM GE5 |36.831→18.822|3.294–3.463 M each, max gap0.18s|29776627→26754428|48.44→54.75|146.79→212.67|

ON tail roughly28–30% of total bytes (all four ~6.65–6.73 MB per flow), OFF ~16–18%; absolute tail bytes decreased but duration increased at lower rate. No claiming application accepted rate as in-window measured speed. CPU/core consumption fell, seconds/GiB rises due lower delivered volume: not a computational-efficiency optimization. Full observed sustained TCP reduced ~55%, quality greatly improved. As expected, overlay forecast15M does not mean actual app receiver15M in window due overhead, timing, buffering and loss; ON formal delivery12.7–13.5M.

## Actual wire/FEC verification

| arch/GE | cumulative logical accepted L3 bytes OFF→ON (all uncertainty0) | ON actual byte budget charge = ledger | ON relay used payload / gated grants | actual client repair planned / generated / driver-copied ON |
|---|---:|---:|---:|---:|
| x64 GE20 |570449075→302344331|302344331|90308612 / 193598|177554 /177554 /177554|
| ARM GE20 |570372458→302792890|302792890|90374148 /186193|177628 /177624 /177624|
| x64 GE5 |597481517→299198132|299198132|94240772 /201617|186223 /186223 /186223|
| ARM GE5 |612800554→299027204|299027204|94109700 /193880|185718 /185718 /185718|

All four end debt0 (terminal after tail; does not prove zero debt in steady state), actual accepted/uncertain bytes no rebase/rollover loss. Three client repair fulfillment100%; ARM GE20 99.9977%, four expired flight rows of177628, pressure_jobs0 in all. OFF same-grade client planned/generated/copied equal (254147/254196/263814/269231 by row). Not FEC downgrade. Actual raw receipts: x64 GE20 artifact17884437654, ARM GE20 17884173862, x64 GE5 17884477402, ARM GE5 17883994549; parsed exact original job logs and ZIP cpu-samples/client.log for formal wire rate, existing FEC, gate stop. No additional ratio tuning initiated because formal ON gross already approximately consumes the configured45M physical budget; blindly increasing prospective ratio would likely recreate wire debt/queue pressure. The manual opt-in successfully protects concurrent small traffic in these tested Linux Native Normal Fixed6 conditions; not a default or proof of all platforms/modes.
