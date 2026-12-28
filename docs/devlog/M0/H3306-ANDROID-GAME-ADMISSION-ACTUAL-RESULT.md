# H3306 Android Game admission parity — exact actual A/B result

Source `b3a38a2d2b8e75024e5ebe0cc0e9bfec4f289f2a`: Android Game A (reserve32) and B (Game4 Fixed TCP admission) independent explicit opt-in. No production default selected in this experiment. A/B both OFF on baseline, no H3305 cold capacity, D disabled, delayed TCP copies disabled. Linux server unaffected. Product defaults/flow-fair otherwise unchanged.

## Reproducible evidence

- [Android x64 native no-probe production](https://github.com/lly8666/wbd-next/actions/runs/52204348305), [Linux x64 exact peer native](https://github.com/lly8666/wbd-next/actions/runs/52204351124) both SUCCESS; exact artifact manifests and hashes verified before executing business; host unit filters H3306/H3285, existing platform and pair regressions passed.
- [Three reserve pairs](https://github.com/lly8666/wbd-next/actions/runs/52205115205) all actual jobs SUCCESS (fourth B job SDK emulator ZIP corrupt before any product run, no result artifact); [independent B-only same-source retry](https://github.com/lly8666/wbd-next/actions/runs/52205421281) SUCCESS. No other repeats.
- Read-only saved artifact extraction [queue/CPU](https://github.com/lly8666/wbd-next/actions/runs/52206015363) and [exact M4 terminal RAW totals](https://github.com/lly8666/wbd-next/actions/runs/52206125115), both SUCCESS; no business rerun. ZIP artifact IDs respectively Game2 Off 18014805316, Game2 Fixed 18013168493, Game4 Fixed A 18013803360, Game4 Fixed B 18014825723.

Each pair used one stock Android API36 x64 AVD, true RAW client with 224KiB effective kernel TX buffers on all lanes, L4 Linux peer, outer-only 400 ms RTT GE5 for Off or GE20 Fixed6, one unlimited upload TCP, 60 sec, exactly 6000 voice sends (100pps) and 12000 bulk UDP (200pps), 60 pings. Both actual process environments verified, expected selectors verified from actual owner readback, exact TCP SHA/EOF and owned Stop for all 8 arms; correct FEC and scoped network evidence in artifacts. No extra test probe enabled. This is a single pair per mode, emulator not physical phone. Pair order alternated A/B where possible; A/B are independent and never combined here.

## Actual business

Baseline → candidate, logical retry = retransmitted inner TCP bytes / first-sent bytes; CPU units = native process CPU seconds / GiB formal TCP delivery, raw tick delta /100 (Android raw ticks retained, nominal HZ100).

| Pair | TCP Mbps | Logical retry % | RTO | Voice missing/6000 | Bulk missing/12000 | Voice RTT p99 ms | Ping delivered/60 (p99 ms) | Client CPU ticks | Client s/GiB | Server s/GiB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Game2 Off A |25.82→21.15|1.922→1.852|2→1|124→141|283→342|832→832|60→57 (842→833)|1841→1647|102.09→111.51|57.39→60.80|
| Game2 Fixed6 A |23.44→28.58|4.106→0.385|1→1|98→32|178→65|418→419|58→60 (848→456)|2081→2348|127.11→117.63|60.23→56.81|
| Game4 Fixed6 A |16.44→13.19|0.089→0.447|1→1|3→0|4→0|473→463|60→60 (468→462)|4035→3611|351.48→391.85|207.06→237.43|
| Game4 Fixed6 B |34.00→32.05|0.136→0.088|1→1|2→0|4→0|465→484|60→60 (513→480)|4441→3788|186.98→169.18|95.24→88.39|

DSACK baseline→candidate respectively 365→336, 96→96, 62→328, 238→118. All candidates observed exactly expected owner scope; A extra32; B active with actual authenticated Fixed6 and no reserve. Zero raw 2s hard-stall recovery attempts/reopens across all 8 arms. No udp eviction on any shared source mailbox and every admitted entry served/pending=0 at Stop.

## Queue causality and RAW actual terminal totals

| Pair | Source cap/peak | Refused [Middle,Local,Elastic] | A extra peak | H3296 attempts/replaced/refused | RAW reject | RAW backpressure | native TCP M4 not-proven copied | sampled positive-short/zero EAGAIN |
|---|---|---|---:|---|---:|---:|---:|---|
| Game2 Off A |128/123→160/117|[6,8,0]→[0,29,0]|3|0/0/0→0/0/0|1594→1478|684→839|294→366|10/1→10/0|
| Game2 Fixed6 A |128/128→160/131|[134,48,0]→[196,51,0]|3|0/0/0→0/0/0|40238→14707|36344→10388|7554→2067|28/7→42/7|
| Game4 Fixed6 A |128/128→160/132|[82,26,6]→[4,4,0]|8|6/0/6→0/0/0|180→17|73→15|0→0|5/1→2/0|
| Game4 Fixed6 B |128/128→128/126|[490,134,4]→[929,238,0]|n/a|4/0/4→0/0/0|1636→2383|987→1428|446→563|52/8→55/7|

The sampled H3285 diagnostic rows are rate-limited, not authoritative total; exact terminal `M0_GAME_M4_TX_REJECT_BREAKDOWN` and `WBD_M0_TCP_M4_CLOCK` are separately reported. All exact RAW route/MTU rejection counts zero; actual total reject includes other categories, not equated to RAW. B observed 33 Middle / 30 Local activations, 1693/2066 scanned, 922/238 early drops, zero low-occupancy admissions in both classes, peak flows 1, invariant_errors 0 and consistent=true. This single-flow scenario proves the gate activates and preferentially drops TCP, not that it protects a second low-rate TCP flow. H3296 consistent all arms.

## Host/guest CPU pressure

Per-core 2s interval samples, `>=95%` busy counts, baseline→candidate. Game2 Off had none on all cores: host max93.2→87.3%, guest90.3→79.3%. Game2 Fixed host [0,0,4,4]/34→[0,1,3,2]/34, guest [2,4]/34→[2,5]/34, max guest99.52% both. Game4 Fixed A host [0,4,12,13]/33→[0,4,11,10]/33, guest [10,14]/33→[5,12]/33; peak 100% both. Game4 Fixed B host [0,9,19,16]/33→[1,9,14,15]/34, guest [10,18]/33→[12,14]/34; max100% both. Thus Game4 host/guest CPU has substantial saturation; do not treat throughput ratio as causal policy improvement. No sustained CPU wall in Game2 Off; occasional high-utilization periods in Game2 Fixed6.

## Decision recommendation (not final product promotion)

- A Game2 Off: no baseline UDP entry rejects, no material queue pressure, adverse actual throughput/voice/bulk. No default.
- A Game2 Fixed6: promising aggregate quality and throughput, real RAW reject/noncopy strongly improved. However, only three extra slots observed, no Elastic/UDP rejects in either arm, TCP queue refusals actually increased, and buffer/kernel pressure varied. No direct mechanism proof that reserve32 caused the RAW recovery; single pair is insufficient to default this. Preserve as explicit experimental candidate and consider D independent all A/B OFF; then assess genuine local pressure, not an unsupported combined attribution.
- A Game4 Fixed6: six original Elastic rejects eliminated, reserve actual use eight and real entry capacity improvement, but −19.7% throughput, increased inner retransmissions and unit CPU, saturation. No default.
- B Game4 Fixed6: exact B active, actual increased early TCP admission rejects (one flow), small UDP quality gain but no evidence of low-occupancy multi-flow protection and raw backpressure worse. Saturation and divergent baseline throughput confound performance. No default on this evidence. A targeted multistream follow-up would test inter-flow protection if needed, but not an automatic broad retest.
- Do not conflate these Android Game source-queue experiments with native socket D capacity. User's original priority is real RAW send capacity and not weakening other business. Recommend both A/B opt-in only pending stronger evidence, D tested independently.

No physical handset, download direction, IPv6, Game2 all individual FEC rates or full multistream matrix qualified. This report documents actual selected sources and observed evidence without new runtime code.
