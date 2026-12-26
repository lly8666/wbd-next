# H3283-A5 — actual glibc allocator attribution, clean/weak and isolated reclaim witness

## Exact scope / method

Product integration `01e342643a977b1f77404994044e3cba8abd5f47`; immutable native binary `5715585dd3c9738f6aac12fa77f8e6893c3c3043`, artifact run [51924040223](https://github.com/lly8666/wbd-next/actions/runs/51924040223). Build inputs (crates/r0 and original native build manifests/tools) verified identical between integrated and built source; ZIP digest, inner SHA256 and manifest independently checked; no product rebuild, changes, allocator knobs, or interposition of malloc/free. Test-only LD_PRELOAD DSO uses a single detached, low-frequency pthread per native process, collecting `malloc_info(0)` once/5s; ordinary 1Hz proc smaps_rollup, phase raw smaps and Go `GODEBUG=gctrace=1`. Clean no trim throughout. Weak only one server-side `malloc_trim(0)` after complete untrimmed 125s remote retirement observation, no live client, no remote /32 route, final independent 30s measurement. The latter is attribution only, not a selected product optimization or throughput result.

Linux x86-64 real routed namespaces, authenticated TLS/native Rust M4, Normal Fixed6 profile6 both peers, actual inner lease MTU1375, unshaped underlay, same native server/client PID and lease across 3×30s application load (four TCP up/four down, 192B UDP 1302pps each direction =2Mbps). Clean 45s quiet after each cycle, weak 45/45/120s. No forced GC; server remains alive after actual client Stop and remote authenticated Health retirement. Each case uses original correct TCP hash/EOF, no synthetic data. Weak GE20 readback each router egress delay200ms => nominal RTT400ms; Gilbert-Elliott actual packet losses 20.0474% / 19.9480% (`1007436 / (4017830+1007436)`, `1046841 / (4201015+1046841)`), not a rate cap.

All values MiB. RSS/PSS/Anon from actual `smaps_rollup`, baseline and idle/retire values last5s median of 1Hz samples; peak actual max RSS within exact gate+30s (exclude app setup/tail). Allocator columns: top-level XML arena system current, free=total fast+rest (includes available chunks/top), mmap=active separately mmapped allocations, and approx nonfree=system−free+mmap. Nonfree is allocator accounting, NOT exact object-level live memory or a leak figure (includes overhead/tcache; excludes other mmap such as Go). Arena system/aspace/free sizes are virtual/chunk accounting, not physical RSS or guaranteed trim-reclaimable bytes. Idle XML in same last5s window; peak nearest XML within ~2.1s, can reflect rapidly changing live allocations and must not be read as instantaneous exact peak decomposition. In particular weak round3 server nearest XML occurred +1.99s after max RSS, already near drain.

## Clean — complete live data, fixture cleanup FAIL preserved

[Run 51928218783](https://github.com/lly8666/wbd-next/actions/runs/51928218783), source `dae0023be304499560bc814931c29f187e855be8`, job160551032645, [raw ZIP17904442639](https://github.com/lly8666/wbd-next/actions/runs/51928218783/artifacts/17904442639) SHA256 `ce81d905b0a62670ab2e68348f57606fc04c5e5180b6c28ca2cac0fe01185c01`, independently CRC-verified. 396 actual samples no exceptions, 79 server/52 client malloc XML; 24/24 nonzero TCP streams exact/EOF, both directions 39060/39060 UDP each cycle, TCP UP100.55/101.13/99.75M DOWN324.37/329.37/329.85M. Server real lease route gone at 80.46s after actual client Stop, server same PID; both native Stop0 and drain receipts, FEC exact repair copied (server 4,135,220/client2,972,745), work queues pending0. Workflow failed final fixture cleanup only because role keys mistaken for concrete namespace names (four deletion attempts used role letters and TUN readback absent); isolated hosted runner teardown, not a successful manual namespace deletion or green workflow. Earlier run51928144543 failed inherited Python preflight before native test; no business. Weak corrected cleanup retained strict actual 2 TUN/4 netns readback.

| Role / stage | RSS | PSS | Anon | arena system | free | mmap | approx nonfree |
|---|---:|---:|---:|---:|---:|---:|---:|
| server connected |21.00|17.49|8.15|6.80|1.60|0.16|5.36|
| server peak1 |58.18|54.47|44.99|36.61|5.73|4.17|35.05|
| server idle1 |55.66|51.96|42.48|36.61|5.73|4.17|35.05|
| server peak2 |59.40|55.69|46.21|40.53|8.74|4.17|35.96|
| server idle2 |59.73|56.02|46.54|40.86|9.30|4.17|35.73|
| server peak3 |60.47|56.76|47.28|42.77|10.45|4.17|36.49|
| server idle3 |61.74|58.03|48.55|42.77|10.45|4.17|36.49|
| server untrimmed remote retire end |48.95|46.65|35.65|34.54|33.67|0.00|0.87|
| client connected |21.55|18.03|8.57|6.80|1.61|0.16|5.35|
| client peak1 |67.46|63.67|54.01|49.70|8.64|2.81|43.87|
| client idle1 |66.89|63.11|53.44|49.70|21.15|2.16|30.72|
| client peak2 |72.73|68.95|59.28|55.29|13.00|2.16|44.45|
| client idle2 |67.69|63.92|54.25|50.25|22.71|2.16|29.70|
| client peak3 |75.40|71.62|61.96|58.20|29.83|2.16|30.53|
| client idle3 |66.95|63.17|53.50|49.50|22.36|2.16|29.30|

Server untrimmed after retirement actual raw high-address anonymous `rw-p` mapping plus contiguous `---p` in aligned 64MiB heap-spacing (14 pairs excluding Go's low address initial 0xc000000000 mapping) retains RSS32.53MiB, 91.2% of actual anonymous RSS35.65MiB. One 27.05MiB mapping unchanged across retirement. This recognizable glibc heap layout is corroboration, not a complete allocator map classifier. Same classification client idle3 47.64 of53.50MiB anonymous. Actual low-address Go initial mapping RSS server1.74→2.16, client2.13→2.15MiB, not full Go heap accounting; no GC log lines. No trim performed; cannot claim clean reclaim quantity other than observed ordinary releases.

## Weak — strict fully green, actual return of physical pages

[Run 51929271101](https://github.com/lly8666/wbd-next/actions/runs/51929271101), fixture source `db5246e629fdf9e612d66b518cb3e9d032e45adb`, job160554328164, [raw ZIP17905251079](https://github.com/lly8666/wbd-next/actions/runs/51929271101/artifacts/17905251079) SHA256 `0798d9b854ddde50157f87db8c7cd6707264dbfaa6ae507c26fc4f5e60d2e04b`, independent CRC and digest. All 24/24 actual exact TCP + native M4 positive, all 6 UDP offer39060 each, UP losses62/35/29, DOWN65/43/63. Actual TCP UP210.97/221.43/221.48Mbps DOWN134.48/153.22/150.27Mbps. 506 actual 1Hz samples zero errors, same PID/sample hard gate, 101 server/67 client XML. Both native Stop0, work credit pending0, real server remote lease retirement80.95s, no remaining route, strict two TUN removal and four namespace cleanup. Actual independent trim smoke on isolated sleep program passed prior to Action (XML parse and positive trim receipt).

| Role / stage | RSS | PSS | Anon | arena system | free | mmap | approx nonfree |
|---|---:|---:|---:|---:|---:|---:|---:|
| server connected |20.97|17.45|8.11|6.80|1.60|0.16|5.36|
| server peak1 |275.94|272.22|262.67|176.24|104.24|139.09|211.09|
| server idle1 (45s) |118.86|115.14|105.60|105.08|82.55|3.17|25.70|
| server peak2 |320.84|317.11|307.57|203.08|111.36|163.18|254.91|
| server idle2 (45s) |209.48|205.76|196.21|205.66|180.88|3.17|27.94|
| server peak3 |315.82|312.09|302.55|179.56|148.50|99.18|130.24|
| server idle3 (120s) |189.28|185.57|176.02|179.56|154.83|3.17|27.90|
| server remote end (untrimmed) |123.66|121.35|110.28|117.48|116.57|0.00|0.91|
| server extra diagnostic trim +30s |22.53|20.22|9.15|86.35|85.44|0.00|0.91|
| client connected |21.42|17.90|8.45|6.80|1.61|0.16|5.35|
| client peak1 |320.17|316.39|306.72|201.42|70.81|91.39|222.00|
| client idle1 (45s) |181.34|177.56|167.83|167.48|144.01|3.17|26.64|
| client peak2 |376.60|372.82|363.09|295.90|145.57|127.21|277.54|
| client idle2 (45s) |267.66|263.88|254.15|249.28|224.69|3.17|27.76|
| client peak3 |370.07|366.29|356.56|298.71|61.73|3.17|240.14|
| client idle3 (120s) |169.98|166.22|156.48|151.46|128.19|3.17|26.44|

After same server PID actual retirement, `malloc_info` already reports 116.57MiB free, nonfree0.91 and direct mmap0. Single explicit test-only `malloc_trim(0)` returned 1, actual monotonic duration 8.227ms. Real per-second trace **−0.10s before trim RSS123.660/PSS121.349/Anon110.281; +0.90s after trim RSS22.531/PSS20.220/Anon9.152; same value through extra 30s observation**. Physically returned 101.13MiB RSS (81.78%) without deleting objects; arena nonfree0.91 unchanged. That directly proves resident free pages, not simply an inference from arena accounting. After trim 85.44MiB free chunk space remains virtually represented, but the physical pages returned. One low-address Go initial mapping RSS2.234MiB identical before/after; final Go GC only occurred about 30s after trim (3→3→1MB), no client GC trace. No released page attribution via allocator internals guessed; exact observed process RSS change is sufficient. Server high-address recognizable 64MiB anonymous split heap pair RSS84.86→5.93MiB, corroborating glibc physical retention. This classifier misses fully committed heap segments, so not exhaustive.

## Engineering conclusions

1. **Cold/idle and remote-retirement RSS are separate from hot peak.** Clean live idle includes fixed bounded retained buffers and allocator free pages. Weak load has much more transient nonfree allocator memory, especially active direct mmap records; ordinary idle has only ~26–28MiB nonfree per still-connected role even with 170–268MiB RSS. Server actual remote-retirement nonfree returns below1MiB. Persistent high RSS after retirement is demonstrably predominantly reclaimable allocator pages, not evidence of orphaned live tunnel objects. Three cycles cannot prove no leak in every path.
2. The independent after-retirement trim is a powerful positive diagnostic; it is not proof that same behavior/cost is safe while traffic active, nor a recommendation for per-packet / periodic unqualified trim. Trim walks arenas and acquires allocator locks; tested one instance in a quiescent server after actual lease retirement only, 8.2ms. If considering product changes, measure a deliberately scoped idle/retirement reclaim policy separately and require actual other-leases/active-traffic QoS, latency, throughput and fragmentation checks. Client still-connected idle reclaim not called in this task; estimate free chunks is not measured reclaim.
3. Reducing weak burst **peak** requires addressing why live allocations and repeated allocations grow under real 400ms/GE20 pressure; trim can reclaim free dirty pages, not live payload/flight data. Prior A1 queue/FEC/M1 evidence and current live mmap peaks should guide targeted owner/flow/buffer review, not shrink all fixed reservoirs blindly or infer an exact hot memory owner from allocator XML. No product defaults, code, FEC or ring sizes changed.
