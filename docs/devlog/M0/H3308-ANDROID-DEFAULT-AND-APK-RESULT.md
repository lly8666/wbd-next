# H3308 Android default sender final representative real qualification and signed ARM64 APK

Exact candidate `485a7ee3f6d3c3f3b6e5fb13a97a1f7b134f486b`.

- Android exact no-probe production x64 and ARM64 native jobs [52224346752](https://github.com/lly8666/wbd-next/actions/runs/52224346752) SUCCESS, manifest/SHA/host selected checks.
- Linux x64 exact no-probe native peer [52224407970](https://github.com/lly8666/wbd-next/actions/runs/52224407970) success.
- Android API36 stock x64 AVD [actual run 52225398969](https://github.com/lly8666/wbd-next/actions/runs/52225398969) **4/4 jobs SUCCESS, 8/8 actual arms VALID**. Each of four mode jobs uses a single runner and two separate fresh authenticated actual 60s sessions, UP and DOWN; one bulk TCP, independent UDP/ping, outer-only GE5 Normal Off or GE20 Fixed6, 400ms RTT. No A/B repetition, no old compatibility, no real handset claim.
- Both actual native process selected /proc env maps empty: delayed retrans knob, old H3307 request, RAW adaptive/cold overrides, prior experimental RAW admission/options, measurement/ACK probes unset. Product H3305D behavior preserved. Both endpoint START enabled1 and correctly scoped Stop, actual elapsed delayed copy and peer real dedup checks. No H3307 PENDING/ACCEPT/FINAL preference negotiation markers. All 8 exact app/origin bytes/SHA/EOF, both native owners joined and owned TUN removed, fixture completed; no fake data. Archived true physical selector/branch and CPU evidence.

| Mode/direction | Formal TCP Mbps | Total exact bytes incl drain | Sender logical retry % | Actual sender extra / peer suppressed | Client/server CPU s/GiB | Voice/bulk misses | Gateway receives, P99ms | Host ≥95% sample counts per core | Guest ≥95% per core |
|---|---:|---:|---:|---:|---:|---:|---|---|---|
|Normal Off UP|15.69|133087232|5.5161|5986/5451|113.08/38.33|304/637|55/60, 833|0/0/0/0|0/0|
|Normal Off DOWN|110.35|846708736|7.5705|51988/44033|28.62/19.03|218/453|57/60, 408|1/1/1/1|1/0|
|Normal Fixed6 UP|16.35|131235840|0.4351|471/456|87.10/41.14|78/178|60/60, 853|0/0/0/0|0/0|
|Normal Fixed6 DOWN|127.73|1007665152|8.1966|68009/48197|31.24/24.46|162/388|57/60, 434|1/1/1/2|1/7|
|Game4 Fixed6 UP|20.43|156352512|0.0176|23/23|280.86/124.69|3/7|60/60, 474|1/10/9/6|11/14|
|Game4 Fixed6 DOWN|49.03|381157376|9.5112|30230/26422|124.90/123.53|100/176|58/60, 556|0/6/12/17|10/18|
|Game2 Fixed6 UP|30.60|234618880|1.1120|2029/2084|126.33/65.27|55/93|60/60, 429|1/1/3/6|5/8|
|Game2 Fixed6 DOWN|52.99|415350784|6.6207|23004/18035|80.59/72.21|212/384|60/60, 418|1/1/1/3|1/4|

All eight major senders produced real positive delayed copies and peer suppressed duplicates. Game logical records can have physical lane duplicates, so suppression need not match copies one-for-one. CPU per-core and quality counters are retained, not an assertion of global performance benefit. H3307 explicit Android comparison is the prior separate evidence; do not pretend these final default smoke numbers form matched OFF/ON with old runs. User-directed defaults selected; no Android default performance claim beyond this qualification.

## Exact packaged ARM64 client

Packaging-only [52226385124](https://github.com/lly8666/wbd-next/actions/runs/52226385124) SUCCESS downloaded the existing verified ARM64 native artifact [18021816480](https://github.com/lly8666/wbd-next/actions/runs/52224346752/artifacts/18021816480); no Go/Rust recompilation. Existing historical H3285 release assembly flags retain same package identity, managed DNS/root/system settings and policy, trace helper ABI (built from exact same-source diagnostic helper). A temporary packaging script changes version 3216→3308 only. Qualification signer fresh; no stable production signing key claimed.

- [Actual APK bundle 18023145576](https://github.com/lly8666/wbd-next/actions/runs/52226385124/artifacts/18023145576), name `h3308-android-arm64`, artifact ZIP SHA256 `d17cd40e6715c390ff8bd8763176ab75e116d34e5b3d5e079d104d6c7abe02a6`.
- File `WBD-Root-0.3308-arm64.apk`, 9692907 bytes, SHA256 `045519902e10bf5cb51d01173e8aee3adf943c066b15cc14c05ca4aab7340b86`.
- Android package `org.wbdnext.rootclient.h3125rxaux`, versionCode 3308, versionName 0.3308, arm64-v8a, minSdk28. APK v3 verify true. Certificate SHA256 `bf67ab9a3ddb5ca58049f846ee3c389856a5f0d20eba3c16b819fb3747c41f04`; if existing installed signing key differs, export config first and only uninstall if install-over rejected.
- Embedded APK client/Rust library byte-for-byte cmp with original native artifact and exact SOURCE; ISA-L license byte-for-byte; policy assets, ZIP, alignment, launch activity, native ABI, no test exports checks pass.
- The APK is a signed qualification package, not a separately physical-handset-tested release. No perf jobs launched after 8 actual arms.
