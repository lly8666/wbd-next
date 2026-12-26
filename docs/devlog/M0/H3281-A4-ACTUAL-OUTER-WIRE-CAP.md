# H3281 A4: real asymmetric configured outer MTU wire proof

Exact final product `5715585dd3c9738f6aac12fa77f8e6893c3c3043`, frozen x64 native [51924040223](https://github.com/lly8666/wbd-next/actions/runs/51924040223) artifact17903235818; verified manifest and SHA256SUMS, no rebuild. Isolated fixture commit943ca633650aa91b3abacb3585394fbc31a8b4ae, one test-only Action [51924753731](https://github.com/lly8666/wbd-next/actions/runs/51924753731) job160540058905/artifact17903041880. Two fresh one-client true original Go TLS/Rust M4 scopes, Normal Fixed6 and Game4 Fixed6. Server configured outer1400, client1460; all four actual underlay veth endpoints MTU1500 (no device shrink or rate to manufacture the result). Server-facing hub interface ingress tcpdump, GRO/GSO/TSO disabled at capture veth, full packet capture/no capture drops; start after actual client ready and server lease route/owner generation publish. Outer IP total length independently re-parsed from raw PCAP and capture direction addresses, no fragmentation or truncation.

| Actual result | Normal Fixed6 | Game4 Fixed6 |
|---|---:|---:|
| Client original receive record offer/MSS |1420/1420|1420/1420|
| Server original receiver record offer/MSS |1360/1360|1360/1360|
| Server actual local TX config |1400|1400|
| Actual authenticated server /32 route native cap, OS TUN MTU |1315|1298|
| UDP DF1 at actual cap (down/up exact nonce receipts) |64/64 +32/32|64/64 +32/32|
| TCP two directions exact hash, EOF |131101B +196613B PASS|131101B +196613B PASS|
| Actual server FEC source/repair receipts |287 /361 copied|292 logical sources /370 repairs copied|
| Captured server→client outer IPv4 packets |652|2675|
| Captured TCP-payload packets |652|2651|
| Internet Protocol total length maximum |1400|1400|
| Actual payload packets ≥1390 |494|1992|
| Actual packets exactly1400 |276|1116|
| Capture kernel drops |0|0|
| IPv4 outer fragmentation |0|0|
| Native process Stop codes client/server |0/0|0/0|
| Actual namespace cleanup |all|all|

Game active lane ports41032/41033/41034/41035 actual TCP payload counts665/662/662/662; total2651 vs 662 logical source/repair ×4=2648 plus3 control. Normal actual one carrier port41032 payload652 vs source/repair648 plus4 control. Captures therefore cover real FEC data and parity traffic without decrypting or inferring encrypted packet type from lengths. Both client and server real FEC6 witnesses present, actual Game4 authenticated TLS/original M4 lane count4, Game actual local cfg1400/1460 and both native lane_wire_min1360/business1298. Normal source client own pre-TLS receive offer remains1420, server A4 configured1400, actual protected route cap1315. No claim every encrypted record individually classified.

**Normal full fixture PASS** including exact server-owned protocol242 route absent after Stop and reader_joined1. Action/job conclusion **failure** due last Game postbusiness assertion expecting Normal-only server log string `V4_PUBLIC_SHARED_TUN_STOP_DRAINED role=server`, after complete real business, FEC and pcap results and both native process Stops. Raw Game log has actual `V4_PUBLIC_GAME_GROUP_STOP_DRAINED reason=server-close remaining_flows=0` server, `V4_PUBLIC_GAME_NATIVE_STOP_DRAINED role=client lanes=4` client, both shared reader_joined1, native process return0, all namespaces cleaned. That specific Game additional postStop route table query was skipped following the overly narrow assertion; no claim of its individual readback. No repeated job; independent pcap reparse verifies wire proof in both modes. No IPv6 physical representative here (A4 unit IPv6 already tested), no real Internet/physical hardware, no full performance matrix.
