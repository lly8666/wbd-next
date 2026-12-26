# H3274 preliminary ordinary Windows Fixed6 sentinel — not selected

UTC 2026-12-26. Independent experimental source `96470877fce92033daf1f8d24ee398f6f575dd1d`; combined H3273 latest admission/cold ingress peak, H3274 new shared-payload relay gate, ordinary source-bound IPv4 ICMP nonce and owned Wintun route, native source-copy and authenticated first-delivery/Wintun-write witness. No central source/default changes; no external rate, manual wire gate, FEC grade, protocol, crypto, retransmission or whole-TUN pause. The shared relay credit limits *all* new Local→Middle TCP payload, including short transactions, not just bulk-flow bytes. Independent x64 Windows build [51902431880](https://github.com/lly8666/wbd-next/actions/runs/51902431880), portable artifact17893254860, two H3274 state/credit tests + H3273 actual capacity/FIFO unit and original family tests PASS, GUI468 PASS. Linux selected H3272 peer exact4e636ac16c7acd42bff69dcabeec174f30fc45cc, run51898605559 artifact17891944178.

Qualification [51902613923](https://github.com/lly8666/wbd-next/actions/runs/51902613923): 4 same-host real two-arm unpaced 4TCP+2M UDP+40 independent raw gateway ICMP+80 exact short transactions, original Fixed6/GE20/100ms; Windows H3273 admission=1 both arms, Linux H3272 selected true-unset both arms. Whole-route qdisc has no rate, two ends actual hash/EOF/Stop PASS. All four Windows jobs fail the intentionally mandatory `actual probe path not enabled` assertion. Both arms actually use original behavior (all H3274 logs absent), so there is no adaptive effect to select:

|rep/raw artifact|TCP delivery Mbps baseline→requested adaptive|UDP loss %|gateway received, p50 ms|short successes ≤2/5/8s|
|---|---|---|---|---|
|1 / 17894626229|239.08→229.65|0.179→0.058|39→40,109→109|80/80/80→80/80/80|
|2 / 17893964966|363.31→355.58|3.000→3.419|40→38,172→172|80/80/80→80/80/80|
|3 / 17894112826|250.22→221.37|2.975→3.943|39→38,141→156|80/80/80→80/80/80|
|4 / 17894217313|423.01→437.68|7.721→7.725|39→38,188→187|79/80/80→79/80/80|

Rep5 originally failed before actual load due capture tag validator lacking exact `-health` label; fixture-only correction `1e8369df0b2cc0aa51b5e38fe1b888981f903500`, single pair [51903216561](https://github.com/lly8666/wbd-next/actions/runs/51903216561) artifact17893774262, actual app-offer48.025M on OFF, UDP0.113%, p50 109ms, short80/80/80 both. Same actual adaptive-path assertion failure; no valid sentinel evidence.

## Boundary and diagnosed next step

Actual raw log confirms authenticated source lease10.66.0.2/32, existing split cold ready, actual profile6 and selected H3273/H3272 startup/stop in both legs; manual wire gates absent. Fixture child uses copied inherited environment and per-arm setting. Post-Ready actual Windows route to explicit fixture gateway has same Wintun ifindex30 as authenticated source. Native worker/TID startup precedes Go Native Startup Ready and OS applied/Ready. Original Worker::start was a silent one-shot GetBestInterfaceEx before actual native business/OS Ready, so cold route readiness is a strong candidate (no exact pre-ready route capture). H3278 independent follow-on is limited to bounded route wait without sending or gating until actual owned route verified, explicit one-time eligibility/reason witness and fail-open on mismatch; no weakening route, authentication or data-path nonce. Until that exact correction produces real verified probes, all H3274 requested adaptive arms remain **not enabled**, not evidence of a QoS improvement or degradation. No default.
