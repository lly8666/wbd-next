# H3285 Android actual sustained business: directional failure retained

Actual stock API36 x64 AVD ordinary network UID, native exact `4cf2d1d3e55f898922994fb534f79262e29547f9` Android/Linux official no-probe native artifact build [51942194149](https://github.com/lly8666/wbd-next/actions/runs/51942194149). Original full actual Android run [51943312234](https://github.com/lly8666/wbd-next/actions/runs/51943312234), raw ZIP [17910583547](https://github.com/lly8666/wbd-next/actions/runs/51943312234/artifacts/17910583547), verified SHA256 b26c4db9c1e54171f6c444e7e57513ee517c8e9e277d47a3816493b829287997 and ZIP CRC. Two initial fixture-only action pin / child source assertion errors occurred before AVD/business; no qualification claimed for them. 4 actual fresh independent legs in one AVD, no link rate cap or artificial loss, 110 s loaded window, two real TCP ordinary app streams, UDP 50pps echo, ICMP to real gateway, 8 spaced 128B request/4096B response short transactions. Actual native selector readback empty, no ACK Probe. Actual Game mode is Fixed profile1 (fixture's original app default), **not Fixed6**; Normal Fixed leg actual profile6 terminal applied1 pending=false. Down Auto terminal client profile0, server profile6 applied2 (natural adaptive states), not a fixed profile claim.

| Mode / direction | TCP exact incl EOF | Receiver formal Mbps / seconds with data | UDP origin / app echo / 5500 offered | UDP echo P99 ms | ICMP received /110; P99 ms | Short exact / 8 | Host server / Android client cores (loaded) |
|---|---|---|---|---:|---|---|---|
| Normal Off UP |0/2|114.38; 92/110|4322/4322|10.40|86;6.11|7|0.259 /0.547|
| Normal Fixed6 UP |0/2|56.40;55/110|2695/2695|15.13|55;46.7|4|0.190 /0.379|
| Normal Auto DOWN |2/2|145.41;110/110|5500/5394|16.44|109;16.0|8|0.462 /0.638|
| Game4 Fixed1 DOWN |2/2|42.87;110/110|5500/5495|58.94|110;58.6|8|0.415 /0.697|

The original failed UP business receipt JSON was not emitted because strict short gate was before writing it. The exact original ordinary-app instrumentation JSON, origin JSON, CPU, raw native logs and Health timestamps remain available. UDP/Ping P99 are **surviving samples only**; they do not indicate smooth failed UP performance. The two upper legs ended Java `no receiver EOF receipt` / origin `TimeoutError`, not legitimate delivered-throughput success.

Off 10-second receiver Mbps bins: 187.826, 199.444, 190.488, 192.220, 177.783, 152.592, 92.959, 42.304, 21.994, 0.557, 0. Fixed6: 129.298, 130.677, 126.470, 123.069, 100.727, 10.139, 0, 0, 0, 0, 0. Last ten seconds of both UP legs: zero of 500 UDP offered at origin or app. Off short final i7 genuine 8.006s read timeout; Fixed6 i4–i7 four consecutive genuine 8s read timeouts, no corresponding origin transaction. Android guest average core busy Off 50.9%/70.6%, Fixed6 46.0%/46.6%, not sustained CPU saturation; DOWN Game/Auto had active guest CPU near 100% on the hotter core.

## Health and real raw dispatch distinction

| UP case | Android local actual copied / not-proven-copy TCP M4 | Loaded Android Health TX copy / server authenticated RX | Last Android→server actual Health copy+seen | Loaded server Health TX copy / Android auth RX | Whole-life Android Health accepted / failed / blocked |
|---|---|---|---|---|---|
| Off |1,330,682 /247,816|6/6|88.5s|7/7|11/54/0|
| Fixed6 |520,454 /181,035|3/3|40.6s|7/7|10/83/0|

Opposite server→Android authenticated Health remained real at Off t97.9,114.4,130.0,144.5s and Fixed6 t101.9,116.4,131.4s after application gate; both UP owners remained alive, no `H3285_HEALTH_TERMINAL` and actual native/owned Stop drained. This is upstream real transfer collapse rather than a dead-peer retirement event, not just short-flow quality. Off actual shared credit peak1019/1056, TCP refused102, no UDP eviction; Fixed6 peak167/1056, no refused or eviction, both H3271 middle admission and sparse UDP protection activation=0. Fixed6 FEC planned889344/sent591440, expired13; cannot attribute to full entrance queue. No actual kernel errno signal retained in this source; the historic Android raw EAGAIN/partial admission and preflight history is a candidate to distinguish, not a diagnosis. Do not inflate socket buffers or replay sealed uncertain frames. Compare a minimal same-AVD 110s old/current Fixed6 UP with exact frozen binaries before labeling a H3285 regression; use isolated diagnostic-only low-frequency first fault if reproducible. No physical phone conclusion.

Normal Auto DOWN loaded Android Health copy174/server auth RX174; server copy207/Android auth RX167 (logged events, low-frequency snapshot timing boundary and batching). Game4 DOWN Android copy7/server seen7; server copy7/Android seen6. Both actual TCP integrity/short/Stop passed. No H3285 false retirement observed. In UP failure both sides had positive early genuine Health, but late actual Android control copy stops with all upstream business. Thus Health priority alone is not an upstream native transport recovery fix.
