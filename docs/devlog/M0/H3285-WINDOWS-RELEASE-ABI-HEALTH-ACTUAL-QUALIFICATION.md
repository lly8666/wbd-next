# H3285 corrected Windows production ABI and sustained actual Health qualification

Original no-probe release source `4cf2d1d3e55f898922994fb534f79262e29547f9` package passed build but **both real Windows startup modes failed**: Normal Fixed6 imported missing `wbd_m0_win_native_v3_start`, Game4 FEC imported missing `wbd_m0_win_game_native_v5_start`. Original raw artifacts [17910625614](https://github.com/lly8666/wbd-next/actions/runs/51943062250/artifacts/17910625614) and [17910515513](https://github.com/lly8666/wbd-next/actions/runs/51943062250/artifacts/17910515513). No business or successful Stop claimed, no release of bad package. Original same-host baseline did not begin due test-owned stale permanent neighbour guard after candidate startup failure. Fixture cleanup corrected using exact owned neighbour match/readback, never overwriting a foreign entry.

Corrected Windows-only ABI source `628245895acdba15f9af87856b35b434be206618` actual delivery [51943602362 / 17910981300](https://github.com/lly8666/wbd-next/actions/runs/51943602362/artifacts/17910981300); exact package native manifest features `m0_v4_embedded_go,fec2_product_record,native_fec_acceleration,winxdp_native_trial`, probe_features=false, lab=false, the native DLL SHA equals the ZIP DLL bytes. Closure receipt `abi-closure.json`, actual official installer and native WinXDP runtime. Linux peer remains exact already-qualified `4cf2d1d3e55f898922994fb534f79262e29547f9` build [51942194149](https://github.com/lly8666/wbd-next/actions/runs/51942194149), whose platform paths are unchanged by Windows-only cfg repair (central audit). Actual business [51943661911](https://github.com/lly8666/wbd-next/actions/runs/51943661911) dispatch `e94a573154c15d9238f7070089dd450f96796cb2`, both actual Windows jobs green. Baseline exact old release probe-compiled native `5df8f4743b7e2fdcb7dcea145cb7db7d019d3632` build [51933601711](https://github.com/lly8666/wbd-next/actions/runs/51933601711), no runtime ACK probe. Same runner, actual WinXDP/Wintun/WSL, 110s bulk TCP, 22 true TCP short req/response exchanges, UDP echo 20pps, actual gateway Ping, real owner and per-core CPU, both actual Stops. Fixed6 weak is real WSL tc RTT100ms and asymmetric rate50/250 plus GE20 model; observed tc drops include shaping/queue and not simply the configured random loss parameter.

| Actual 110s workload | Old Fixed6 weak | Corrected Fixed6 weak | Corrected Game4 Fixed FEC clean |
|---|---:|---:|---:|
| TCP exact/hash+EOF |4/4|4/4|4/4|
| Receiver UP/DOWN Mbps |32.399 / —|32.320 / —|92.015 / 47.045|
| Each bulk flow positive per-second actual receiver progress |110/110|110/110|110/110|
| Short 128B request/4096B response ≤2s |22/22|22/22|22/22|
| UDP origin received /2200 |2105|2126|2159|
| UDP exact echo received /2200 |2105|2126|2157|
| UDP echo P99 ms |125|125|47|
| Gateway ICMP received /110 |107|100|110|
| ICMP P99 ms |129|129|27|
| Windows client CPU cores (mean sampled process) |0.172|0.167|0.711|
| Linux server CPU cores (loaded window) |0.312|0.294|2.024|
| Windows host per-core load range |33–49%|24–46%|94–98%|
| Loaded local Health copy and opposite auth unique RX client/server |no H3285 marker|6/6; 7/7|7/7; 7/7|
| Native Health priority lifetime due/attempts/copied |n/a|13/13/13|14/14/14|
| XDP real sustained-zero-credit episodes |n/a|0|0|
| Both actual owned Stop |PASS|PASS|PASS|

Weak same-host bulk −0.24%; small UDP delivery improvement with more ICMP missing (one sample, real weak link, no causal isolated attribution), CPU modestly lower. Game4 runner near whole-host CPU saturation, not a clean measure of single-unit performance. Two corrected true Native WINXDP RX/TX Ready and Stop, real 4/4 hash/EOF and all short transactions, no authenticated dead disconnect; local Health copy and actual opposite authenticated RX independently witnessed. Neither real run triggered ≥1s zero-credit stall; native SDK/Rust fault-injection oracle provides separate mechanism evidence, not a live-stall cure claim. Raw download ZIPs SHA256 and CRC independently verified: [corrected Fixed6 candidate 17910606800](https://github.com/lly8666/wbd-next/actions/runs/51943661911/artifacts/17910606800), [old Fixed6 baseline 17911225341](https://github.com/lly8666/wbd-next/actions/runs/51943661911/artifacts/17911225341), [corrected Game4 17910562433](https://github.com/lly8666/wbd-next/actions/runs/51943661911/artifacts/17910562433).
