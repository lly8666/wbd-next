# H3298 Windows ordinary flow-fair uplink: actual single-arm baseline

## Scope and provenance

- Actual GitHub Actions [52042786280](https://github.com/lly8666/wbd-next/actions/runs/52042786280), attempt 2, native build job 160917618883 and actual job 160920039428 both SUCCESS. Product Windows and Linux x64 native source **0be845f30a2a7ad0a0badbfdd8efd096e8a922f6**, fixture-only HEAD **0be554ef233faba56022a555b028a93c8f64089d**. No Windows A/B production modification. Exact native artifact, bundled installer repeated installation and original CLI `flow-fair` receipt, one native owner each, Linux l4 peer, owned Stop both, kernel Windows inner MTU 1355. Clean IPv6 outer, nominal added RTT 0, independent router outer TCP443.
- First attempt package failure was official Wintun HTTP503 Backend.max_conn reached from raw.githubusercontent.com; actual job skipped. Exact failed-job retry succeeded. Only one actual business run.
- Artifact `h3298-win-flowfair-up-fixed` [17949588740](https://github.com/lly8666/wbd-next/actions/runs/52042786280/artifacts/17949588740), SHA256 digest `c7d021eb018f500077c2f1961d1026aed9fa71dc3d24fdf52d10ab1932c199ff`. Key raw member paths `result/outer-win-starvation/flow-fair/{arm.json,runtime.log,outer-qos.json,actual-product-receipt.json,client-lifecycle.log,server-lifecycle.log}`. WSL and original CLI actual, not GUI runtime or simulation.
- 75-second Normal Fixed6 mixed UP, four unlimited TCP, three high-frequency UDP, two 100pps sparse UDP echo flows, direct bypass 5pps. 15s idle and 10s recovery. Both source owner processes pinned to respective CPU0, app CPU1–3; Windows and WSL guest share physical host without verified physical isolation. A/B/D forced off on Linux peer. No additional product probe.

## Business results

| UDP payload/rate | accepted | total received | missing | generator not sent | actual pps |
|---|---:|---:|---:|---:|---:|
| 128 B, 6000pps |433840|433840|0|16160|5784.53|
| 128 B, 6000pps |439888|439888|0|10112|5865.17|
| 1152 B, 2000pps |147784|147784|0|2216|1970.45|
| 128 B, 100pps |7479|7479|0|21|99.72|
| 1152 B, 100pps |7486|7486|0|14|99.81|

All 3 high UDP nonce/sequence accounting, zero duplicate, zero origin socket drops and >70% sustained offer; window-only delivery 433664/439693/147713 and tails 176/195/71. No blocked send. High flow max silence 57.67/47.55/57.58ms. Low flows all accepted received and echoed, no socket drop or echo error; no consecutive missing. The listed generator skips are not tunnel losses.

| Sparse flow | idle RTT P99 (ms) | pressure P50/P95/P99/max RTT (ms) | pressure >idle baseline+50/100/150ms | recovery P99 (ms) |
|---|---:|---|---|---:|
|128 B|10.03|19.46/37.25/56.85/112.45|115/2/0|38.74|
|1152 B|9.79|19.55/37.76/56.97/100.38|116/0/0|37.53|
|Direct 128 B 5pps|1.85|1.79/6.71/15.84/24.02|0/0/0|3.22|

Direct accepted/received/echoed 375/375/375 pressure, no drops. Low receive max gaps 64.55/68.33ms. RTT from Windows sender only; no cross-OS one-way clock claim. Direct RTT increases under workload; shared host/WSL jitter not negligible. No unqualified claim tunnel-only or source-only latency.

TCP receiver-window throughput 115.163 Mbps total (21.86/30.06/25.90/37.34 Mbps), 1,079,655,376 business-window bytes, all 4 exact SHA/EOF, no zero-receive seconds, max silence 56.89ms, no send timeouts. Total accepted/delivered 1,127,022,592B incl 47,367,216B tail; do not measure throughput by counting tail. Short initial UDP4/TCP hash+EOF each direction passed.

## Localization and CPU

Original Windows source receipt: `pressure_scans=42903 udp_drops=0 deferred=0 pressure_deferrals=42903 pressure_qualified_turns=0`. A substantial number of transient source pressure turns did not become repeated qualified overload losses; no demonstrated ingress loss to remedy. Windows scheduler `flow-fair` preseal stage; reorder counter 0 is not proof ordinary batch sorting absent (small-strict counter). XDP TX published/completed 4302357/4302357, invalid=0, credit_limited=0, completion_waits=0; RX391551, dropped/truncated=0. Linux Raw AF_PACKET received4302346 drops=0; server credit peak487/1056, admitted/served TCP865065 UDP20052, refuse/evict/pending0; TX published/completed391544/391544, full/pending0. Router and server TUN qdisc drop delta0; softnet drop delta0 (time_squeeze +211 across guest CPUs), server UDP RcvbufErrors/SndbufErrors/InErrors0. Origin sockets report zero drops. Delivered direct and all accepted sparse/high UDP zero observed loss. Source driver credit is not the FEC dynamic source cap; current receipt does not expose per-batch strict-flow occupancy or upstream Wintun ring backlog. Therefore cannot assert absence of every internal delay.

CPU across 100.25s sampled idle/load/recovery (20 snapshots): Windows process 40.22 CPU-s = 0.401 core, whole runner avg73.83%, load intervals ~87.28–92.05% peak, none >=95%; WSL product 75.74CPU-s =0.756 core, guest whole avg50.04%, load ~61.93–63.81%, none >=95%; host/guest not physically isolated. Windows peak RSS116616KiB; Linux33336KiB. These are process/whole runner averages; not proof all individual bottlenecks unsaturated.

## Decision

Do not implement an unconditional Windows A or B port from Linux shared-source queue. Current source architecture is a staged Wintun batch plus at most one carried pressure packet; generated Middle/Local FIFO is not a durable ready UDP queue. Actual transient pressure is carried safely here, no qualified overload or UDP ingress loss. Size-neutral A-like replacement of already read known UDP tail would need real repeated local pressure/refusal, exact same capacity, valid cost accounting and FIFO/settle invariants; current data do not justify it. A B-like cross-batch DRR requires real simultaneous per-flow backlog not exposed in this architecture; adding queues to emulate Linux could worsen latency. The RTT tail remains measurable but not localized to source by these counters. Keep current ordinary path, no broad extrapolation to Win Off/Auto/Game or other host/load/line conditions; this is one valid actual representative Fixed6 baseline only, not an A/B superiority test.
