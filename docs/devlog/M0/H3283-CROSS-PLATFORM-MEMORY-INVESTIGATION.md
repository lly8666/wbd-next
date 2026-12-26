# H3283 — Repeated native process memory pressure, idle retention and allocator census

Frozen product: central `01e342643a977b1f77404994044e3cba8abd5f47` (H3282). Native build `5715585dd3c9738f6aac12fa77f8e6893c3c3043`, [51924040223](https://github.com/lly8666/wbd-next/actions/runs/51924040223), exact product input trees matched at each fixture. All memory test/telemetry changes only in separate experimental branches. No product behavior change, no release or promotion.

## Conclusion

After actual traffic stops, process private anonymous resident memory often remains well above startup/warm connection baseline. This is real, especially Normal Fixed6 on long-RTT lossy links. It is **not valid** to label all retained RSS a leak, nor to claim indefinite memory growth is excluded by three cycles. Same-PID repeated pressure and true remote lease retirement distinguish retained memory from still-active sessions. The independent glibc census shows a substantial amount is already free inside the allocator after actual lease teardown. Platform-specific fixes require separate performance and memory verification.

## Linux actual workload

[Main Actions 51928205877](https://github.com/lly8666/wbd-next/actions/runs/51928205877), [full 10-run original curve report](https://github.com/lly8666/wbd-next/blob/7acf31064f35298f92796720431738b40ebcac2e/docs/devlog/M0/H3283-LINUX-MEMORY-REPEATED-PRESSURE.md). Same service/client process and authenticated lease, three 30s 8-TCP independent streams (4 up/4 down)+2 Mbps UDP each direction, 45s connected idle after each; client Stop, 125s same server observation including actual remote lease retirement. Real dual Rust TCP M4 receipts, not private-peer bypass. 396–417 1Hz samples per group, no sampler errors. 9/10 complete business qualification: all eight clean x86_64/aarch64 representative modes + x64 weak Fixed6. ARM weak first round 4 upload TCP hit deadline, subsequent rounds exact, hence its memory curve is real but workload cannot be treated as normally qualified performance comparison. Weak link actual loss ~20%, RTT configured 400ms.

Measured process RSS MiB, median final five samples of idle windows; ranges across clean native jobs:

| Mode | Client connection baseline | Client load peak | Client last connected idle | Server connection baseline | Server load peak | Server last connected idle | Server after true retire |
|---|---:|---:|---:|---:|---:|---:|---:|
| Normal Off/Fixed6/Auto, clean | 20–22 | 61–79 | 55–71 | 19–21 | 52–64 | 47–61 | 42–47 |
| Game4 Fixed6 clean | 45–46 | ~52–53 | ~52 | 44–45 | ~51 | ~49 | 38–39 |
| x64 Fixed6 weak | 21.1 | 259.5 | 192.2 | 20.8 | 200.9 | 175.2 | 119.7 |
| ARM Fixed6 weak (first round qualified pressure but incomplete TCP) | ~20 | ~390 | ~189 | ~19 | ~326 | ~195 | ~190 |

Linux cold service baseline ~12–13 MiB. x64 weak three settled RSS client 162.1/161.8/192.2, server 109.1/123.1/175.2. Server retirement observed at 85s (H3282 original Health90) then retained 119.7 RSS / 117.5 PSS / 106.5 anonymous. All 24 TCP exact hash/EOF, UDP offer qualified; TCP uplink 137.57/139.37/141.33 Mbps downlink84.69/83.96/78.64. Artifact 17905010723 SHA256 `f5bf102be3c9492f6b47739bc20a356151cc5c726fbf47f73726e21b91ba18df` and ZIP CRC independently verified. ARM weak client idle 103/248/189, server 102/140/195; server retires ~83s. Original ARM first upload round failure retained.

20 native role Stop receipts all pending=0; 19/20 admitted=served, the remaining ARM weak client difference1 explicitly accounted UDP eviction. Normal M1 fixed pool 2,048 slots/4,390,912 bytes (~4.19 MiB); all actual M4 copied>0, not_proven=0. x64 weak FEC RX peak server9,059,833 bytes (8.64 MiB), client8,271,979 bytes (7.89 MiB), insufficient to alone explain hundred MiB RSS. At actual retire original service Rust owner logs flows_and_sockets_dropped=1 / authenticated-health90 remaining=0; existing fd/socket counts stable. Not ordinary kernel file cache, not an unconsumed work queue.

## Linux allocator attribution independent clean Fixed6

[51928218783](https://github.com/lly8666/wbd-next/actions/runs/51928218783), original 17904442639. Independent test-only low-frequency `malloc_info()` census, 396 process 1Hz samples, server79/client52 XML snapshots, no per-packet hooks/no trim, actual 24/24 TCP exact/EOF, every 39060 UDP offered received both directions, uplink~100 and downlink325–330 Mbps. Both native Stop0 and actual server lease retire80.46s; workflow itself red due test-only cleanup dict keys (do not claim green), valid raw traffic/memory evidence preserved. See [detailed A5 results](https://github.com/lly8666/wbd-next/blob/7679eb0cc767b07149663ba968fdb07022b4b8db/docs/devlog/M0/H3283-A5-GLIBC-MEMORY-ATTRIBUTION.md).

- Server baseline RSS/PSS/Anon 21.00/17.49/8.15MiB; idle1 55.66/51.96/42.48, idle2 59.73/56.02/46.54, idle3 61.74/58.03/48.55. After real remote retirement ~45s, 48.95/46.65/35.65. malloc_info arena system34.54MiB / free33.67MiB / estimated nonfree0.87MiB / direct mmap0. Approximately 32.53MiB of actual anonymous resident memory in identified typical glibc arena mappings; consistent with allocator retaining freed pages rather than active lease bulk data. XML arena system is allocator accounted address space, not equal RSS; system−free+mmap is estimate including metadata/tcache, not exact application live bytes.
- Client baseline21.55/18.03/8.57; idle1 66.89/63.11/53.44, idle2 67.69/63.92/54.25, idle3 66.95/63.17/53.50. Last allocator system approximately49.50 / free22.36 / estimated nonfree including mmap29.30 MiB. Connection intact; live fixed pools and ongoing protocol objects coexist with free allocator residency. No monotone increase across last cycles.

## Weak Fixed6 allocator census and causal return-to-OS confirmation

[51929271101](https://github.com/lly8666/wbd-next/actions/runs/51929271101), job160554328164 **strict SUCCESS**, original artifact17905251079. Exact same 400ms RTT/GE20 (actual rc0 20.0474%/rs0 19.9480%) and H3282 product, 24/24 TCP hash/EOF, both Stop0, 2/2 TUN +4/4 netns cleanup, 506 1Hz samples without errors, 101/67 allocator XML snapshots. Third connected idle extended to 120s; then actual client Stop and server remote retirement at80.95s, observed125s before **any** intervention.

| Process | Warm connection RSS/PSS/Anon | Load RSS peaks1/2/3 | Idle1 RSS/PSS/Anon 45s | Idle2 RSS/PSS/Anon 45s | Idle3 RSS/PSS/Anon 120s |
|---|---|---|---|---|---|
| server |20.97/17.45/8.11|275.94/320.84/315.82|118.86/115.14/105.60|209.48/205.76/196.21|189.28/185.57/176.02|
| client |21.42/17.90/8.45|320.17/376.60/370.07|181.34/177.56/167.83|267.66/263.88/254.15|169.98/166.22/156.48|

MiB; five-sample idle medians. At server idle3, arena system179.56/free154.83/nonfree+mmap27.90 MiB, client151.46/128.19/26.44. High connected residual mostly allocator free pages; afterward actual server lease teardown drives estimated glibc live utilization to low level but not RSS.

**Direct post-retirement intervention, laboratory-only:** server original PID3029, unmodified remote-idle endpoint RSS/PSS/Anon123.66/121.35/110.28 MiB, glibc arena system117.48/free116.57/nonfree0.91, mmap0. Only once after terminal measurement a test-only census thread in the same original PID invoked glibc `malloc_trim(0)`, rc=1, elapsed8.227372ms. First sample within0.9s RSS/PSS/Anon22.53/20.22/9.15 and same after30s, no process restart; release101.13MiB RSS (−81.8%). Arena system86.35/free85.44/nonfree0.91, so virtual free arena accounting still exists while physical RSS returned to OS. Go GC occurred only at final stage, after the immediate RSS collapse. This causal observation proves large **already-free native allocator pages** are the principal post-retirement RSS retention mechanism in this exact Linux weak-link test. During real load, estimated nonfree+mmap near peaks ~255/278 MiB, so hot peak is a separate real in-use/high-water pressure problem, not fixed by trim. No product default trim added. No trim of still-connected endpoint or concurrent other leases was validated.

Original ZIP independently downloaded: 854,791 bytes, SHA256 `0798d9b854ddde50157f87db8c7cd6707264dbfaa6ae507c26fc4f5e60d2e04b`, CRC OK, receipt qualification true, exact same PID, 506 samples. Same sample arithmetic independently reproduced. This establishes an actual route to returning memory to OS without assuming RSS=live object count, but performance effect while actively serving users requires separate controlled product experiments.

## Android AOSP16 actual native process

[51928129745](https://github.com/lly8666/wbd-next/actions/runs/51928129745) 2/2 success, stock rooted x64 AVD, Normal Off and Fixed6 respectively. Same native PID, ordinary separate Android traffic App 2 TCP down + UDP/Ping, 3×20s real business, 60s connected idle. 103/103 samples/no errors; six business TCP receipts exact hash/EOF; original native server/client exits and TUN cleanup. Not physical handset or product GUI Java process.

| Mode | Client preheat PSS | 1st cold | 2nd cold | 3rd cold | Last client RSS | Last client anonymous |
|---|---:|---:|---:|---:|---:|---:|
| Off |32.52|50.40|51.66|51.35|77.92|35.38|
| Fixed6 |32.67|48.24|51.21|50.42|76.98|34.41|

Off warm/final PSS delta18.83; Fixed6 delta17.75. VMA named Scudo primary+secondary PSS +18.40/+17.21 MiB (about98/97% of residual increment); named allocation-region residency alone does NOT prove all that memory is free. Native CLI has no ART heap provider; do not interpret dumpsys zero as no C heap live allocations. Ordinary traffic app Java heap PSS ~0.96–1.20 MiB separate process. Server PSS Off20.27→48.96→54.73→51.11; Fixed6 20.60→54.39→61.19→62.18 (latter sequence grows over three cycles; additional iterations needed to prove plateau). Actual formal TCP down ~235–238 Mbps Off, ~156–158 Fixed6; authentic data, not physical phone. Original artifacts 17903499573/17904811776.

## Source findings (without product modifications)

- `crates/wbd-engine/src/v4_rust_tcp/pktkit/vtcp/autotune.rs`: 256MiB atomic GLOBAL is buffer **growth** allowance above per-endpoint initial logical window, not whole-process hard cap. Actual Vec capacity, per-flow maps, initial logical allowances, per-owner pools, FEC, driver/system memory are not all counted. TCP large send/receive rings drop when empty, TIME_WAIT flow metadata can persist ~60s, Close/Drop releases budgets; HashMap/VecDeque capacity or libc arenas may remain high. Do not shrink live advertised window or reset TCP state merely to lower RSS.
- `crates/wbd-engine/src/v4_fec2_live_rx.rs`: per-owner FEC RX bounded MAX_ACTIVE896/MAX_STORED_BYTES48MiB, age150ms. Existing `retire` triggered by new valid FEC input; no idle expiry timer in current products. Stop clears cache. Safe future narrow correction invokes existing expiry only when elapsed >150ms, retains retired masks/actual_k and first systematic delivery contract, respects same authenticated scope. Existing RX deadlines/receive wakeups should be reused without spin polling. Logical FEC cleanup changes cannot explain all observed weak-link retained memory. LINK reassembly has similar bounded age/call-driven expiration.
- Win native WinXDP precommitted RX16384×2048≈32MiB, TX2048×4096≈8MiB per owner; Wintun and other memory separate. Linux/Android per-owner M1 finite slots, true driver kernel memory not same process RSS. Original module budget design document not proof of actual all-process cap.
- Rare Linux epoll registration/delete failure may leave flow map entries until owner Drop; not reproduced or causal proof here. Normal closure/retire witnesses show cleared queues. Earlier WinXDP "RSS" test names refer to Receive Side Scaling; not Resident Set Size memory history.

## Engineering direction (no default selected)

1. Measure live owners/blocks/actual allocations and allocator/process resident metrics separately, expose process policy rather than infer from RSS alone. 
2. Reuse existing timers for overdue FEC/fragment cache retirement; no reduction of active recovery window.
3. If controlled allocator census/trim establishes reclaimable pages, evaluate low-frequency global-gated OS memory release only after process-wide idle/all active lease work drained. Do not trim every packet or while unrelated leases run, and do not lower active TCP performance by indiscriminate buffers/GC. Validate same-host full workload, tail latency, loss, throughput, rewarming, CPU/GiB and memory.
4. Android Scudo, Win native allocator and Linux glibc mechanisms differ. Windows working-set eviction alone is not release of private committed memory. Do not copy glibc trim blindly. Long-running multi-client memory budget needs whole-process accounting, not 256MiB autoflow growth alone.

## Additional qualification status

- Windows high-load attempts [51928064431](https://github.com/lly8666/wbd-next/actions/runs/51928064431) and [51928761361](https://github.com/lly8666/wbd-next/actions/runs/51928761361) did not qualify three fully drained business cycles: simultaneous bidirectional bulk and then 4 independent downlink flows showed original end-of-stream/identity timeouts. Preserve raw results but do not infer post-drain memory from incomplete transfer. The qualified first Game4 Fixed6 cycle in original 51928064431 did pass all four true bidirectional TCP hash/EOF and a 60s same-process idle: Win PrivateUsage118.1→142.3 MiB, WorkingSet121.5→138.6, WSL service RSS/PSS/Anon44.6/42.6/32.2→57.4/55.4/44.9. Its second round connection establishment failed, so this single-cycle retained memory witness is not a repeated plateau/leak/allocator qualification. Off partial workload's private85.5→110.9 did not have complete EOF, not genuine qualified idle.
- One controlled Win Fixed6 representative [51929585956](https://github.com/lly8666/wbd-next/actions/runs/51929585956) currently pending. Weak x64 allocator census and strictly post-retirement trim intervention [51929271101](https://github.com/lly8666/wbd-next/actions/runs/51929271101) completed and verified as above. No further matrix expansion.

```feature-impact
{"kind":"none","ids":[],"reason":"Record frozen-source actual cross-platform memory diagnosis and limitations only; no product or default behavior changes."}
```
