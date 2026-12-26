# H3288 original Windows small-strict UP voice congestion baseline

## Exact scope

- Original product `3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1` (H3286/H3287), Win original package [51958589726](https://github.com/lly8666/wbd-next/actions/runs/51958589726), actual portable ZIP SHA256 `631d4193eee2ed951f09f950b39ae0f465b64e1dd02d64248de850c848946ae4`; same-source Linux peer [51956423565](https://github.com/lly8666/wbd-next/actions/runs/51956423565). Manifest checks, actual clean bundled driver install/reinstall, no test probes, 95-symbol ABI closure. Independent fixture source `6d95068f7d4fcf897dab5b15bc3db7c296bc02cb`; [51971294666](https://github.com/lly8666/wbd-next/actions/runs/51971294666) **2/2 jobs, 2 actual legs**, no retries, no rebuilt product. Explicit client rank high, small-strict through original CLI, actual Native W1Q and server L4. Normal Off artifact17920972573; Normal Fixed6 artifact17920898172. Authenticated Fixed6 profile checked by original fixture. No H3288 C/D/A/B or UDP trace enabled.
- Actual IPv6 Win→WSL routed endpoint, independent original WSL namespace; clean outer without rate, netem or injected loss. 4 unlimited TCP; small128B UDP nominal24k/12kpps Off/Fixed6; large1152B nominal2kpps; distinct low-rate 128B voice50 and voice100 UP, direct same routed IPv6 WAN 5pps UDP echo bypass WBD. Voice 15s idle/75s pressure/10s recovery; TCP and bulk formal75s, explicit drain/hashes, actual offers counted separately from source planned schedule. Windows sender perf_counter RTT only and guest receiver relative arrival gaps, no cross-OS absolute OWD assertion. No claim of guest and host physical core isolation. Windows product mask1, app mask14; guest server threads pinned guest CPU0 (taskset verified), guest app CPUs1–3.
- Purpose identify if Linux D's massive pre-admission voice drop reproduces on original Windows upload. Not a Win D test or whole platform/mode promotion.

## Actual formal pressure metrics
| Mode | TCP Mbps | TCP formal bytes | TCP tail bytes | Every flow SHA/EOF + zero silent seconds | Small UDP actual accepted / missing / % | Large UDP actual accepted / missing / % | Small/large socket drops |
|---|---:|---:|---:|---|---:|---:|---:|
|normal|330.849|3101710351|41461745|4/4, 0|1731712/0/0.00000%|145296/0/0.00000%|0/0|
|fixed|407.839|3823493739|48897429|4/4, 0|871424/96/0.01102%|147936/7/0.00473%|0/0|

Per-flow goodput (Mbps) / max receive silence (ms):
- normal: 81.292/47.443, 116.019/39.256, 65.926/47.081, 67.611/48.568; all accepted=delivered and SHA EOF exact, no send timeouts. Original preliminary bidirectional short TCP/UDP (separate unloaded smoke, not loaded short-flow matrix) exact.
- fixed: 124.447/42.706, 99.663/45.931, 46.000/41.792, 137.729/35.406; all accepted=delivered and SHA EOF exact, no send timeouts. Original preliminary bidirectional short TCP/UDP (separate unloaded smoke, not loaded short-flow matrix) exact.

|Mode/voice|planned|accepted/received/echoed|generator missing|RTT idle p50/p99 ms|pressure p50/p95/p99/max ms|P99 excess vs idle median ms|RTT excess50/100/150ms misses|receiver max gap ms|recovery p99 ms|
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
|normal/voice50|3750|3750/3750/3750|0|1.623/4.811|19.581/37.188/58.488/128.705|56.865|62/4/0|89.383|15.562|
|normal/voice100|7500|7478/7478/7478|22|1.621/7.966|19.282/37.047/58.007/111.691|56.386|111/7/0|59.863|15.192|
|normal/direct|375|375/375/375|0|1.635/2.097|1.856/8.713/17.949/35.479|16.314|0/0/0|219.324|3.423|
|fixed/voice50|3750|3750/3750/3750|0|1.569/6.201|16.371/31.112/47.173/77.35|45.604|24/0/0|60.726|13.915|
|fixed/voice100|7500|7494/7494/7494|6|1.568/4.819|16.35/31.605/47.173/88.139|45.605|49/0/0|51.579|16.174|
|fixed/direct|375|375/375/375|0|1.567/2.04|1.603/6.224/11.424/31.068|9.857|0/0/0|218.393|3.05|

All accepted voice packets and echoes were delivered, with no socket drops, errors, consecutive missing or blocked sends, in every phase and mode. Generator missed count is NOT tunnel loss. Direct control is 375/375 in pressure both modes, zero deadline misses, but its RTT p99 rises from 2.097/2.040ms to 17.949/11.424ms, real underlay host/WSL jitter. Cannot subtract P99 values as a one-way attribution, but tunnel voice additional latency remains above direct. Existing small-strict actually reorders; no need to claim driver pressure when absent.

## Existing native stage receipts

### normal
```
WBD_DUAL_RUST_TCP_OWNER_START generation=4294989646 server=false mtu=1369 carrier=windows-normal
WBD_M0_ARCH_WIN_OWNER mode=w1q single_bidirectional_worker=1
WBD_WINDOWS_NATIVE_PACKET_SCHEDULER carrier=normal scheduler=small-strict stage=ready_before_seal
WBD_M0_ARCH_WIN_RX_EXTRA mode=w1q ready_after_full=1
WBD_WINDOWS_NATIVE_PACKET_SCHEDULER_STOP carrier=normal scheduler=small-strict reordered_turns=55863 reordered_sources=694295 stage=ready_before_seal
WBD_M0_WORK_SOURCE_STOP carrier=windows-normal work=[7160129, 0, 3929505] pressure_scans=31425 udp_drops=0 deferred=0 pressure_deferrals=31425 pressure_qualified_turns=0
WBD_DUAL_RUST_TCP_OWNER_STOP generation=4294989646 flows_and_sockets_dropped=1 carrier=windows-normal
WBD_XDP_TX_STOP published=4283322 completed_before_close=4283322 pokes=239389 invalid=0 stats_hr=0x00000000 credit_limited=0 completion_waits=0
WBD_XDP_RX_STOP received=242373 batches=67018 waits=26142 dropped=0 truncated=0 stats_hr=0x00000000 queues=1 received_bytes=39037565
WBD_WINDOWS_NATIVE_DISCONNECTED_V1 wal_restored=1 rust_stopped=1
WBD_CLIENT_QOS_APPLIED server=true priority=2 small=true carrier=normal backend=l4
WBD_DUAL_RUST_TCP_OWNER_START generation=1 server=true mtu=1369 carrier=normal
WBD_M0_WORK_SOURCE_STOP carrier=normal work=[437605, 2, 30123]
WBD_CLIENT_QOS_READY_STOP server=true generation=1 small=true reordered_turns=0
WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=843 admitted=[2386735, 1, 15061] served=[2386735, 1, 15061] refused=[0, 0, 0] udp_evicted=0 pending=0 work=[7160129, 2, 30123]
WBD_DUAL_RUST_TCP_OWNER_STOP generation=1 flows_and_sockets_dropped=1 carrier=normal
WBD_M0_ARCH_L4_STOP published=242366 completed=242366 full=0 kicks=107746 pending=0
```

### fixed
```
WBD_DUAL_RUST_TCP_OWNER_START generation=4294989646 server=false mtu=1355 carrier=windows-fixed
WBD_M0_ARCH_WIN_OWNER mode=w1q single_bidirectional_worker=1
WBD_WINDOWS_NATIVE_PACKET_SCHEDULER carrier=normal scheduler=small-strict stage=ready_before_seal
WBD_M0_ARCH_WIN_RX_EXTRA mode=w1q ready_after_full=1
WBD_WINDOWS_NATIVE_PACKET_SCHEDULER_STOP carrier=normal scheduler=small-strict reordered_turns=51275 reordered_sources=401650 stage=ready_before_seal
WBD_M0_WORK_SOURCE_STOP carrier=windows-fixed work=[8918141, 0, 2216797] pressure_scans=58628 udp_drops=0 deferred=0 pressure_deferrals=58628 pressure_qualified_turns=0
WBD_DUAL_RUST_TCP_OWNER_STOP generation=4294989646 flows_and_sockets_dropped=1 carrier=windows-fixed
WBD_XDP_TX_STOP published=9027946 completed_before_close=9027946 pokes=513598 invalid=0 stats_hr=0x00000000 credit_limited=0 completion_waits=0
WBD_XDP_RX_STOP received=723973 batches=113287 waits=36098 dropped=0 truncated=0 stats_hr=0x00000000 queues=1 received_bytes=144141348
WBD_WINDOWS_NATIVE_DISCONNECTED_V1 wal_restored=1 rust_stopped=1
WBD_CLIENT_QOS_APPLIED server=true priority=2 small=true carrier=normal backend=l4
WBD_DUAL_RUST_TCP_OWNER_START generation=1 server=true mtu=1355 carrier=normal
WBD_M0_WORK_SOURCE_STOP carrier=normal work=[603690, 4, 30149]
WBD_CLIENT_QOS_READY_STOP server=true generation=1 small=true reordered_turns=0
WBD_M0_WORK_CREDIT_STOP capacity=1056 peak=632 admitted=[2972630, 2, 15074] served=[2972630, 2, 15074] refused=[0, 0, 0] udp_evicted=0 pending=0 work=[8917811, 4, 30149]
WBD_DUAL_RUST_TCP_OWNER_STOP generation=1 flows_and_sockets_dropped=1 carrier=normal
WBD_M0_ARCH_L4_STOP published=723966 completed=723966 full=0 kicks=166367 pending=0
```

## Resource and independent lower-layer observations

Stable fully interior pressure intervals (relative gate+15s, exclude transitions): product CPU-equivalent and per-core utilization. Windows host CPU0 is pinned product plus OS/VM work, not product-only; guest CPU0 is pinned server, guest CPU3 substantial softirq. Raw CPU samples and per-second app bins in artifacts. No inter-run throughput comparison; hosted runners differ.

|Mode|Win product cores|WSL product cores|Win core0 mean/≥95% intervals|Guest core0 mean/≥95% intervals|Guest CPU3 softirq mean %|Win whole-host mean pressure %*|Guest total mean pressure %|
|---|---:|---:|---:|---:|---:|---:|---:|
|normal|0.546|0.971|97.95%/12 of 12|97.79%/12 of 12|72.92|93.53|66.25|
|fixed|0.615|0.977|94.66%/4 of 13|98.38%/13 of 13|86.17|89.96|64.27|

* arithmetic mean of equal sampled logical-core busy percentages. Whole pre+pressure+recovery original receipt spans ~100s: Win product42.3125/46.9531 CPU s, guest74.15/74.79 CPU s. These spans are not isolated pressure CPU equivalents. Exact stable-window equivalents above.

All root router and server namespace actual qdisc deltas drops=0, overlimits=0, requeues=0. Guest origin UDP socket drops and UDP SNMP error deltas zero. Root and server namespace /proc/net/softnet_stat are same global per-CPU counters, not two independent counts; do not add them. Off softnet drops0; Fixed6 guest CPU3 softnet drops5343 (other CPU drops0); fixed actual inner bulk missing103, voice none. The softnet packet count is not a mapping to unique business losses; FEC/outer replication/raw receive can differ. No packet-by-packet exact causality asserted for those 103. All source pressure UDP drops0, no qualified turns (old guard), all XDP TX copies completed, zero XDP credit-limit/wait, RX drop/truncate zero, server mailbox accepted=served and peak843/632 of1056, refused0/evicted0, L4 fully drained. Win source queue not the demonstrated loss point in either case.

- normal: `softnet [processed, dropped, time_squeeze] per core delta = [[2401236,0,12],[70229,0,0],[80070,0,0],[8590585,0,200]]`; guest server UDP SNMP nonzero deltas {"Tcp::RetransSegs":258,"Udp::InDatagrams":1891986,"Udp::OutDatagrams":14978}; zero error keys omitted. Full qdisc deltas in receipt.

- fixed: `softnet [processed, dropped, time_squeeze] per core delta = [[2141441,0,3],[105605,0,2],[149730,0,0],[18068382,5343,186]]`; guest server UDP SNMP nonzero deltas {"Tcp::RetransSegs":263,"Udp::InDatagrams":1034250,"Udp::OutDatagrams":14993}; zero error keys omitted. Full qdisc deltas in receipt.

## Decision

The Linux D problem (24–36% sparse voice loss at a saturated source mailbox) does not reproduce on Windows Normal Off/Fixed6 in these true mixed uplink cases. Existing small-strict is active, no source UDP pressure drop, every admitted voice packet received and echoed. Some real excess RTT tails remain; host/guest load and direct control confirm WSL jitter, while original pipeline adds further time, but exact stage cannot be isolated from aggregate counters. Fixed6 bulk residual tiny, guest softnet drops are a plausible contributor, not proved one-to-one. Do not mechanically implement Linux protected deque at Windows source: current Wintun unread ring has no safe per-tuple peeking/bulk removal, and only existing bounded ready/carry is owned. No evidence for Win D default or extra source buffering from this experiment. Preserve results, no further runs or product change.
