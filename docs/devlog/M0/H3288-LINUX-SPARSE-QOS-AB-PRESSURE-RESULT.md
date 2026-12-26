# H3288 A/B Linux sparse QoS experiment: exact pressure evidence and selection

## Immutable scope

- Candidate source `7ee366d0d742bea8242daae0e836313268b465ce`; unchanged H3287 production QoS baseline is arm 00 with only the two H3288 candidates explicitly disabled. H3287 scheduler small-strict and protected QoS semantics remain; production/default release not promoted. A `WBD_H3288_READY_QOS`, B `WBD_H3288_INGRESS_QOS`; four arms 00,10,01,11. Both endpoints /proc environ checks, actual strict START/STOP enabled/disabled, original owner rank0/small=true, exact candidate flags witnessed; legacy H3221,H3271,reserve32, wire-budget and ACK probes were not forced.
- Exact dual-ISA native no-probe build [51965005812](https://github.com/lly8666/wbd-next/actions/runs/51965005812), x64 peer artifact 17917604911, ARM64 peer 17919375500; production_release=true, test_probe_exports=false, three required Rust features, SHA256SUMS and source manifest independently checked. Both jobs passed.
- Fixture-only merge `f9cfd5d3689863636b6bcfaa2c274d96a618c400`; compared to candidate only three fixture/draft/workflow paths added. Only one actual workflow [51965918001](https://github.com/lly8666/wbd-next/actions/runs/51965918001), 5/5 jobs, 18/18 actual legs (16 pressure + 2 flow-fair control), no repeated valid tests. Original artifact IDs: x64 Normal-UP 17919860034, x64 Fixed-DOWN 17919183116, ARM Fixed-UP 17919106804, ARM Normal-DOWN 17918884421, x64 flow-fair control 17918489216.
- Each arm uses ordinary original CLI/TLS and shared TUN fresh namespaces, 15s quiet voice prelude, 75s bulk pressure, 10s post-offer recovery; actual shared CLOCK_MONOTONIC namespace offsets checked. Both directions 128-byte voice packets (UP 50pps, DOWN100pps) with real nonce/sequence echo, same-size high-pps UDP (Off24kpps / Fixed12kpps) and 1152B UDP2kpps in tested bulk direction, four unlimited TCP bulk flows, eight short TCP transactions, gateway ping, independent WAN direct UDP echo5pps. No external rate limit or injected loss; netem only 25ms each direction, limit262144, real qdisc readback. Sender owner affinity one actual logical core, receiver another, generator remaining CPUs; actual CPU per-core and per-worker recorded. Different order each runner, comparison within same machine only.
- All 16 pressure arms offered totals matched within 7% every class, every bulk UDP receiver and every voice/direct endpoint socket drop counter zero, no corrupt/unknown nonce or unoffered sequence, all TCP SHA/EOF and Stop exact, no TCP formal zero-receive seconds in any bulk flow. All 128/128 loaded short TCP transactions completed within 2s and 3200/3200 loaded gateway pings replied; this does not prove voice QoS. All 16 direct WAN pressure flows 375/375 packets and echoed, zero losses/deadline misses; all actual router qdisc drops zero. All 32 endpoints L4 published=completed, full=0, pending=0; no RAW recovery here (L4 backend). Fixed6 actual FillFairGraded depth2/profile6/RX896 both ends throughout.

## Per-arm actual voice

Each row uses 75s pressure window. UP 3750 and DOWN 7500 packets accepted in every arm, no generator misses. OWD uses same Linux monotonic time namespace. `loss` is missing/accepted actual data; deadline counts include all missing and received data beyond that arm's quiet baseline OWD median +50/100/150ms. RTT deadline counts likewise include missing echoes. P99 of received packets/echoes only; do not let loss bias masquerade as latency improvement.

| group | arm | UP loss % | UP OWD/P99 RTT ms | UP OWD deadline miss 50/100/150 | UP RTT deadline miss 50/100/150 | DOWN loss % | DOWN OWD/P99 RTT ms | DOWN OWD deadline miss 50/100/150 | DOWN RTT deadline miss 50/100/150 | DOWN longest accepted-loss run |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| x64 Normal Off UP | 00 | 0.00 | 34.36/59.85 | 1/0/0 | 1/0/0 | 0.00 | 26.26/60.17 | 0/0/0 | 2/0/0 | 0 |
| x64 Normal Off UP | 01 | 0.00 | 35.49/61.04 | 1/0/0 | 1/0/0 | 0.00 | 26.05/61.38 | 0/0/0 | 3/0/0 | 0 |
| x64 Normal Off UP | 10 | 0.00 | 36.71/62.35 | 1/0/0 | 1/0/0 | 0.00 | 26.23/62.62 | 0/0/0 | 2/0/0 | 0 |
| x64 Normal Off UP | 11 | 0.00 | 36.35/61.82 | 1/0/0 | 1/0/0 | 0.00 | 26.25/61.73 | 0/0/0 | 3/0/0 | 0 |
| x64 Fixed6 DOWN | 00 | 0.00 | 25.97/216.75 | 0/0/0 | 3595/1935/780 | 30.60 | 190.94/216.14 | 7197/4541/2665 | 7198/4572/2671 | 7 |
| x64 Fixed6 DOWN | 01 | 0.00 | 26.11/212.12 | 0/0/0 | 3594/2024/606 | 29.23 | 185.81/211.03 | 7190/4685/2375 | 7192/4726/2382 | 7 |
| x64 Fixed6 DOWN | 10 | 0.00 | 26.41/213.05 | 0/0/0 | 3587/1679/809 | 34.31 | 186.15/211.89 | 7192/4052/2747 | 7194/4095/2751 | 8 |
| x64 Fixed6 DOWN | 11 | 0.00 | 26.69/207.06 | 0/0/0 | 3602/2123/723 | 34.17 | 181.75/207.54 | 7202/4761/2658 | 7203/4810/2662 | 9 |
| ARM64 Fixed6 UP | 00 | 0.00 | 27.43/52.66 | 0/0/0 | 0/0/0 | 0.00 | 25.39/52.45 | 0/0/0 | 0/0/0 | 0 |
| ARM64 Fixed6 UP | 01 | 0.00 | 25.87/51.08 | 0/0/0 | 0/0/0 | 0.00 | 25.41/51.07 | 0/0/0 | 0/0/0 | 0 |
| ARM64 Fixed6 UP | 10 | 0.00 | 27.20/52.40 | 0/0/0 | 0/0/0 | 0.00 | 25.45/52.15 | 0/0/0 | 0/0/0 | 0 |
| ARM64 Fixed6 UP | 11 | 0.00 | 25.73/51.04 | 0/0/0 | 0/0/0 | 0.00 | 25.47/51.06 | 0/0/0 | 0/0/0 | 0 |
| ARM64 Normal Off DOWN | 00 | 0.00 | 26.29/143.65 | 0/0/0 | 3572/593/590 | 36.04 | 117.12/142.76 | 7153/2704/2703 | 7155/2706/2703 | 8 |
| ARM64 Normal Off DOWN | 01 | 0.00 | 26.30/143.77 | 0/0/0 | 3591/540/532 | 35.23 | 118.84/144.26 | 7195/2647/2642 | 7201/2648/2642 | 7 |
| ARM64 Normal Off DOWN | 10 | 0.00 | 28.23/217.13 | 0/0/0 | 3564/2464/1870 | 55.53 | 190.20/215.64 | 7106/5313/4299 | 7112/5334/4303 | 17 |
| ARM64 Normal Off DOWN | 11 | 0.00 | 28.23/216.94 | 0/0/0 | 3383/2086/1527 | 51.45 | 190.16/217.15 | 6836/4867/3984 | 6849/4882/3994 | 15 |

## Actual bulk, CPU and physical path

TCP Mbps is actual receive window, not sender accepted/tail. Tail kept separate, all delivered hash/EOF exact. Both bulk UDP loss denominators actual accepted; each receive socket drop=0; direct underlay loss=0. CPU cost per received GiB includes actual formal TCP+UDP voice/bulk; comparisons same runner/role only, not absolute cross-host throughput.

| group | arm | TCP Mb/s | TCP tail bytes | small bulk offered / lost | large bulk offered / lost | sender CPU core eq / s per GiB | receiver CPU core eq | sender core intervals >=95% | direct RTT p99 ms |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| x64 Normal Off UP | 00 | 202.32 | 5655645 | 1795584/31587 | 149904/1575 | 0.994/34.40 | 0.621 | 74 | 50.547 |
| x64 Normal Off UP | 01 | 188.33 | 5620815 | 1797008/64369 | 149912/3074 | 0.992/36.53 | 0.602 | 74 | 50.338 |
| x64 Normal Off UP | 10 | 186.40 | 5618100 | 1796336/85879 | 149908/3765 | 0.993/36.94 | 0.760 | 74 | 50.907 |
| x64 Normal Off UP | 11 | 176.73 | 6145120 | 1796144/157143 | 149904/7170 | 0.993/38.81 | 0.736 | 74 | 50.327 |
| x64 Fixed6 DOWN | 00 | 291.82 | 4627897 | 899440/565325 | 149976/62745 | 0.979/27.01 | 0.702 | 68 | 50.253 |
| x64 Fixed6 DOWN | 01 | 296.40 | 6179688 | 899536/564737 | 149924/63081 | 0.979/26.61 | 0.719 | 67 | 50.247 |
| x64 Fixed6 DOWN | 10 | 259.19 | 5595980 | 899360/539422 | 149952/62633 | 0.980/30.21 | 0.881 | 67 | 50.252 |
| x64 Fixed6 DOWN | 11 | 276.22 | 4981492 | 899168/559872 | 149972/65854 | 0.979/28.49 | 0.901 | 69 | 50.278 |
| ARM64 Fixed6 UP | 00 | 379.02 | 6573959 | 899856/1043 | 150000/120 | 0.999/20.65 | 0.625 | 74 | 50.146 |
| ARM64 Fixed6 UP | 01 | 368.64 | 7479410 | 899616/755 | 149984/86 | 0.999/21.19 | 0.615 | 74 | 50.143 |
| ARM64 Fixed6 UP | 10 | 373.46 | 6782511 | 899536/833 | 149984/93 | 0.998/20.93 | 0.714 | 74 | 50.141 |
| ARM64 Fixed6 UP | 11 | 354.89 | 6798648 | 899712/793 | 149976/87 | 0.998/21.94 | 0.695 | 74 | 50.144 |
| ARM64 Normal Off DOWN | 00 | 616.81 | 6305867 | 1797936/1274644 | 149948/79039 | 0.984/13.18 | 0.900 | 68 | 50.358 |
| ARM64 Normal Off DOWN | 01 | 636.45 | 6667009 | 1798640/1288839 | 149968/80799 | 0.997/12.96 | 0.927 | 74 | 50.298 |
| ARM64 Normal Off DOWN | 10 | 602.64 | 19018776 | 1797264/1334814 | 149896/98537 | 0.993/13.68 | 0.750 | 74 | 50.319 |
| ARM64 Normal Off DOWN | 11 | 613.13 | 28933167 | 1796400/1254188 | 149844/92487 | 0.997/13.47 | 0.760 | 74 | 50.336 |

All pressure source owner process CPU near one core, and actual source CPU intervals >=95% shown (of 74 approximately one-second intervals). The exact CPU single-core limit intentionally tests local service overload, not line congestion. No arbitrary physical rate limiter. Every bulk flow remained active in every formal second; this is not a universal no-starvation guarantee.

## Queue conservation: source ingress explains actual missing packet count

All pressure source WorkMailbox capacity/peak 1056/1056, pending0. Classes are Middle, Local TCP, Elastic UDP. A source Middle refusal is an attempt, not a unique lost TCP segment. Elastic refuse+UDP evicted is compared with this source-direction actual missing small bulk, large bulk, voice direct data and reverse-direction voice echo. With full nonce/sequence sender/receiver accounting this equation matches **16/16 exactly**. No need to infer through a carrier/FEC gap. Example x64 Fixed DOWN 00: missing bulk+down voice 630365 plus 551 missing echoed UP voice =630916; source refused Elastic527637+evicted103279=630916.

| group | arm | source refused Middle / Local / Elastic | UDP evicted | actual missing in source direction incl echoes | A priority work | B activations / promoted Local+Elastic / strict evicted / strict protected | B examined |
|---|---|---:|---:|---:|---:|---:|---:|
| x64 Normal Off UP | 00 | 3/241/22472 | 10690 | 33162 | 0 | disabled | — |
| x64 Normal Off UP | 01 | 3/225/45623 | 21820 | 67443 | 0 | 3/150+12707/8/1047 | 199350932 |
| x64 Normal Off UP | 10 | 12/185/59218 | 30426 | 89644 | 30816 | disabled | — |
| x64 Normal Off UP | 11 | 11/201/108850 | 55463 | 164313 | 30814 | 3/150+11797/22/1958 | 200566858 |
| x64 Fixed6 DOWN | 00 | 598262/0/527637 | 103279 | 630916 | 0 | disabled | — |
| x64 Fixed6 DOWN | 01 | 615278/0/528020 | 102473 | 630493 | 0 | 8/140+114/2/43 | 26364676 |
| x64 Fixed6 DOWN | 10 | 458864/0/490303 | 115011 | 605314 | 106156 | disabled | — |
| x64 Fixed6 DOWN | 11 | 541665/0/516115 | 112827 | 628942 | 110866 | 8/130+162/5/37 | 26394368 |
| ARM64 Fixed6 UP | 00 | 106/306/714 | 449 | 1163 | 0 | disabled | — |
| ARM64 Fixed6 UP | 01 | 104/419/446 | 395 | 841 | 0 | 5/149+18206/0/138 | 149884253 |
| ARM64 Fixed6 UP | 10 | 235/811/550 | 376 | 926 | 150366 | disabled | — |
| ARM64 Fixed6 UP | 11 | 719/784/735 | 145 | 880 | 138620 | 6/150+17378/0/6 | 158338599 |
| ARM64 Normal Off DOWN | 00 | 1584702/0/1131933 | 225043 | 1356976 | 0 | disabled | — |
| ARM64 Normal Off DOWN | 01 | 1642030/0/1153472 | 219340 | 1372812 | 0 | 9/139+452/25/186 | 35026240 |
| ARM64 Normal Off DOWN | 10 | 352079/0/1136521 | 302779 | 1439300 | 41802 | disabled | — |
| ARM64 Normal Off DOWN | 11 | 307231/0/1039036 | 312942 | 1351978 | 43640 | 13/141+860/25/16713 | 35122062 |

B activated when real pressure present in every B1 source arm. Nevertheless in DOWN modes B actually promoted only hundreds and supplementary strict evictions stayed 2–25, versus source queue refusal+evict of 0.6–1.4 million. A also genuinely executed priority work. The red quality is not an absence of selector activation. B UP scans reached 149–200 million examined entries in these workloads, an important bounded-work implementation cost rather than theoretical zero overhead.

Fixed6 raw source FEC receipts: ARM Fixed UP all 8 endpoints planned=generated=driver_copied and zero deadline/pressure/Stop debt. x64 Fixed DOWN server 00 planned3,133,931/copied3,133,700 (99.9926%), A10 2,877,876/2,877,758, B01 3,176,616/3,176,335, AB11 2,998,214/2,998,026; each pressure_jobs=0 and stop queued/flight=0, very small deadline expiry. Both ends every Fixed6 mode actually applied unchanged profile6, no FEC reduction. Underlying L4 driver complete on every endpoint and actual direct-WAN echo stable. RAW stall recovery not exercised, because actual selected backend was L4; no claim about RAW performance.

## Low-load scope control

x64 Normal Off flow-fair 11 then 00, 35s measurement plus same quiet/recovery. Both flags explicitly set at /proc native env (1/1 versus0/0), authentic rank0 small=false carrier=normal backend=l4, no new A/B runtime markers on either endpoint, owner start/Stop exactly1/1, test probes absent. UP1750/1750, DOWN3500/3500, direct175/175 all data+echo, zero loss/deadline miss in both arms. 11 vs00 P99 OWD up25.436 vs25.614ms, down25.617 vs25.612ms; RTT up50.801 vs50.973ms, down51.016 vs51.142ms; short8/8 each P99~101ms, Ping120/120 p99 50.8 vs51.1ms; CPU server0.60 vs0.57s, client0.59 vs0.56s during sample window, zero qdisc drop. This verifies scope exclusion and ordinary low-load connectivity, not a statistically significant speed claim.

## Selection

- A/AB not selected: genuine priority-work activated, but x64 Off UP has zero actual voice loss already and 00→A/AB bulk TCP down 7.9%/12.65%, same-size bulk UDP loss higher. ARM Normal DOWN A/AB voice loss deteriorates 36.04→55.53/51.45%, P99 OWD 117→190ms, no defensible promotion. x64 Fixed DOWN also shows worse voice loss with A/AB and throughput trade-off.
- B alone has some benefit in specific pressure cases (ARM Normal DOWN TCP616.81→636.45Mbps, voice loss36.04→35.23%; ARM Fixed UP already no voice loss, modest P99 improvement) yet 35% DOWN voice loss and large deadline deficits remain; x64 Off UP loses bulk throughput and more high-pps UDP with no voice benefit. Not default selected.
- Root cause of actual DOWN UDP loss is **source admission/eviction under saturated source worker/system capacity**, exactly conserved for all pressure legs. Direct WAN control, qdisc, socket, carrier and Fixed6 repair evidence exclude treating those observed losses as external line or WSL noise. Scheduling already admitted ready work cannot recover those dropped inputs. C should be separately evaluated as pressure-adaptive bounded new bulk TCP credit, preserving ACK/control, voice and existing FEC. No product mutation here, no additional test initiated. H3287 baseline release remains unchanged.

```feature-impact
{"kind":"updated","ids":["linux-client-qos"],"reason":"H3288 experimental exact Linux A/B QoS pressure evidence and non-selection; no production default change"}
```
