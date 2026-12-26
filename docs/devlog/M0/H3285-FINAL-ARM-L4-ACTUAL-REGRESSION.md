# H3285 exact final ARM L4 native release functional regression

Final product source `00a5f5657fc7eb97d7eecd18dd44d6636963852b`, tree `a7574040e2cb5c07848577defceafd97908bc333`. Actual official release ARM native peer [51948715917 / 17912591746](https://github.com/lly8666/wbd-next/actions/runs/51948715917/artifacts/17912591746), not newly compiled for this test. Manifest strict source, architecture=aarch64, production_release=true, test_probe_exports=false, rust_features=[m0_v4_embedded_go,fec2_product_record,native_fec_acceleration], SHA256SUMS validated. Fixture dispatch `c57448aae58beaac460f3b16edaa9b4b5985c85d`, one actual job [51949577441](https://github.com/lly8666/wbd-next/actions/runs/51949577441). Candidate actual source and binary source both 00a5. No legacy baseline, Windows/Android repetition, or new build. Actual raw artifact [17911824926](https://github.com/lly8666/wbd-next/actions/runs/51949577441/artifacts/17911824926), SHA256 90d684812aef8ad368a668e9cdd033c1ed4ac6fee612d735c7083b29bc440e54 and ZIP CRC independently verified.

Actual ARM64 Linux Normal Fixed6 clean 110s full-duplex, native real independently routed TUN app endpoints and original authenticated owner/middle, 4 up +4 down streams, 2Mbit/s 192B UDP each direction, 24 loaded 128B→4096B short req/response, real gateway ping, 1Hz owner CPU; normal defaults, actual process environment no probe/experiment overrides. Both roles actual `WBD_CLIENT_QOS_APPLIED ... carrier=normal backend=l4`. Original `H3285_RESULT qualification=true`.

| Metric | Actual final source |
|---|---:|
| TCP receiver formal UP/DOWN |292.676 /453.500 Mbps|
| Whole-stream hash+EOF |8/8 exact|
| Positive receiver seconds UP/DOWN |110/110 each|
| UDP UP received/offered; P99 |143220/143220, 0 lost;0.957ms|
| UDP DOWN received/offered; P99 |143220/143220, 0 lost;1.724ms|
| Gateway ICMP received/sent; P99 |220/220;2.42ms|
| Loaded short ≤2s/total; postload |24/24;8/8|
| Process CPU mean server/client |1.313/1.465 logical cores|
| Actual loaded local Health copy and opposite unique auth seen |7/7 both directions|
| Actual RAW stall or recovery markers |0 both roles|
| False Health dead-retire |0 both roles|
| Actual native TCP M4 copied / non-proven |client 3049185/0; server4719040/0|
| Both native owner Stop |exit0/exit0, actual native and shared TUN Stop drained|

## Original red CI and exact offline FEC gate reconciliation

The supplemental `H3285_FINAL_L4_ACTUAL` verdict in the original job has all gates true except `actual_fixed6=false`, so the original job correctly remains red. This is a **fixture regex prefix mismatch**, not actual profile or business failure. The attempted regex looked only for `V4_PUBLIC_MIXED_NORMAL_FEC_EFFECTIVE` (used by mixed/shared peer fixture). This dedicated Linux single-mode server emits the different canonical actual marker `V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE role=server mode=fixed profile=6 requested=1 applied=1 pending=false`. Actual client `V4_PUBLIC_FEC2_READBACK role=client mode=fixed requested=1 applied=1 profile=6 pending=false`. Actual authenticated per-client ready `V4_PUBLIC_PER_CLIENT_NORMAL_FEC_READY mode=fixed profile=6 cipher=1 authenticated_TLS=1 original_Rust_M4=1`. Both native FillFairGraded pipeline depth2 profile6, both actual copied sources+repair totals:

- Client source 5,542,229 / repair 6,927,987; planned==sent, notready0, M4 source/parity noncopy0.
- Server source 6,014,786 / repair 7,519,370; actual repair/source≈1.25 consistent Fixed6 16+20.
- Client RX source/parity accepted exact actual server copies; decoder rejected0, TUN failed0.

Independent offline readback checks precisely requested=applied=1 positive, terminal actual profile6, pending=false both roles, exact source and actual L4, original data/quality/Health/Stop guards true. Therefore the **actual final ARM L4 product functional regression qualifies**, without rewriting the original red CI status or rerunning benchmark. Unique actual final sample is a functionality/no-RAW-recovery fence smoke, not performance improvement causal test or live Linux RAW recovery validation. Previous Android scope and strict Fixed6 tail-quality red remain in separate actual recovery report. No further testing dispatched.
