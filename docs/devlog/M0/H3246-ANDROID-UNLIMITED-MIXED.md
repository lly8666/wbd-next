# H3246 Android actual unlimited mixed baseline

Frozen native source `1769f1f27cd1254264ccee7cb06d5440a265211b`, fixture branch base `3388ccde295465ca54188e619596d5bc5cbb85b9`. Android amd64 actual native build [51886894352](https://github.com/lly8666/wbd-next/actions/runs/51886894352) artifact17887413547, Linux x64 peer reused from [51883279232](https://github.com/lly8666/wbd-next/actions/runs/51883279232) artifact17886648791. Native manifest/hash and unchanged product tree proof. No product edits, no outer bandwidth shaping, manual wire budget absent, no ACK_PROBE. Stock API36 emulator with real Android ordinary application UID, no physical handset or cellular inference. Initial actual original short TCP SHA/EOF/4 UDP exact followed by 20-second 2-flow TCP mixed with independent app 50pps/192-byte UDP echo (directional origin receipt vs return receipt) plus actual app-owned ICMP ping to 10.66.0.1 sourced from authenticated tunnel lease. Each TCP flow reports actual receiver formal-window bytes and both ends exact lifetime SHA/EOF. CPU captures original product PIDs raw ticks and each host/guest CPU.

## First run (not a complete pair)

[51887317736](https://github.com/lly8666/wbd-next/actions/runs/51887317736), job160420409993, original ZIP artifact17888181981. One native session Fixed6 first UP then DOWN.

- UP passed actual two TCP exact bytes/EOF: formal receiver 261306288 bytes /20s =104.5225Mbps, final lifetime 265486336 bytes. All 20 receiver bins both flows active. UDP actual offered1000, origin992, returned992 => uplink missing8/1000, reply missing0/992, echo p99 17.148ms. Actual ICMP20/20, p50 5.46, p95 9.37, p99 12.6ms. Product CPU whole measured wall26.64s: server741 ticks(7.41 CPU seconds), Android1467 raw CPU ticks (normally100/s, retain raw), no physical phone claims.
- Subsequent DOWN after UP on same lifetime failed: origin `sock.sendall` took45s timeout; Android app read timeout, not a final TCP SHA comparator failure. Native logs aggregate client local delivered data18811307B, Middle received21154823B, server Middle output21956616B including initial short and other traffic; then client live tx/rx stopped moving for ~45s, CPU fell near idle. No queue admission full/refuse/evict (client peak309/1056, server95/1056); client TCP ingress full0, server full0. Actual client native RAW aggregate source M4 noncopy61609 of249313 accepted sources prior to driver, parity M4 noncopy96800; generated313394, copied216337. Cannot attribute to exact syscall errno without per-signal observation or isolate lifetime order from one run. Initial UP still valid; DOWN UDP/ICMP futures not serialized due TCP exception; not measured. No later modes reached. Do not treat this as qualified complete pair. Root cause not yet proven; possible carrier transport completion/backpressure rather than source mailbox capacity.
- Independent leg fixture-only correction makes every profile/direction own separate native Start/Stop in same emulator, retaining partial bytes/hash/bins/errors and independent UDP+ICMP receipts for TCP timeout, but keeps exact TCP/EOF and real ICMP as hard qualification. Confirm both owned TUN interfaces removed before proceeding to a next leg after exception. Same source and artifacts. [51888017328](https://github.com/lly8666/wbd-next/actions/runs/51888017328) in progress at recording.

No product code changed or default promoted.

## Independent session rerun (complete)

[51888017328](https://github.com/lly8666/wbd-next/actions/runs/51888017328), job160422606232, original artifact17888866431. All eight real actual app legs pass. Each mode/direction separate owned client/server startup and Stop in same API36 emulator; no persistent bidirectional lifetime stall was tested, original failure not disproven.

| Mode | Load | TCP receiver Mbps | UDP app sent/origin rx/app echo rx | UDP echo P99 ms | ICMP replies/20 | ICMP P50/P95/P99 ms | raw CPU ticks server/client (including tail ~26s) |
|---|---|---:|---|---:|---:|---|---|
| Fixed6 | Up |145.71|1000/983/983|14.47|20|2.55/7.51/51.4|765/1623|
| Fixed6 | Down |191.04|1000/1000/957|15.38|20|7.13/12.6/13.9|892/1408|
| Off | Up |275.47|1000/963/962|9.95|17|25.2/47.5/47.5|892/1683|
| Off | Down |305.60|1000/1000/948|17.67|19|6.19/9.2/9.2|752/1352|
| Auto | Up |162.50|1000/996/996|11.50|19|3.50/26.9/26.9|827/1684|
| Auto | Down |204.13|1000/1000/956|16.84|19|7.38/11.4/11.4|875/1415|
| Game4 Off | Up |91.16|1000/1000/989|147.22|20|17.8/21.5/156|813/1757|
| Game4 Off | Down |64.58|1000/1000/994|146.43|20|6.16/17.2/56.5|759/1627|

M4 actual copied / noncopy direction difference remains: Android fixed6 UP source accepted332116 / noncopy75360, parity generated415951 / copied304752 (noncopy111143), TCP M4 copied255763 / nonproven75246; Auto profile5 UP source367872 / noncopy64068, parity generated367800 / copied295244 (noncopy72550), TCP M4 copied302758 / nonproven64010; Off UP TCP copied589556 / nonproven68089. Normal DOWN Android TCP and both directions Linux server TCP M4 noncopy0, Android Normal Fixed6 and Auto DOWN source noncopy0. No FEC downgrade; Fixed6 terminal both profile6 requested1 applied1 pending=false, Auto profile5 both. Normal mailbox client cap1056 UP/DOWN peaks Fixed215/327, Auto273/263, Off1025/377; Fixed/Auto all no refuse/evict; Off UP Middle231/Local189 refused, UDP0, Down0. All Normal Linux server no refuse. Game4 original cap128 UP/DOWN client peaks128/120; UP Middle861/Local443 refused, DOWN Middle48/Local2 refused; UDP refuse/evict0 both. Game4 UP TCP M4 nonproof396, DOWN0; server0 both. Game4 Off both ends real FEC Off, no Fixed claim. Android default sparse scope actual Normal START/STOP map_consistent=true/errors0, Game remains unset off. No ACK_PROBE enabled or observed. Need cap-free RAW actual kernel signal diagnosis first before a change to retry/route authority. Physical mobile devices NOT_RUN.
