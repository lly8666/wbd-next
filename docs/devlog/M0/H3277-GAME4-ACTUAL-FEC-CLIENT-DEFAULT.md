# H3277 — actual Game FEC Linux client scoped default qualification

UTC 2026-12-26. Exact frozen `f5512dbc36a506ce6787dd922ee4573cfe103105` on independent `experiment/h3277-game-tcp-admission-default`, parent H3276 source with only cold selector change in `v4_embedded_go.rs` blob `c3d31612f71785630ab1e31171d3b18891138c1c`. Ingress algorithm blob unchanged `5760c8bfb7de45db670bf0e9a054bba7be888ca4`, Normal H3273 logic unchanged. [Action 51903481098](https://github.com/lly8666/wbd-next/actions/runs/51903481098), two native x64/ARM builds and four business qualification jobs, seven actual legs.

Scope: cold actual Game4 Linux client only when actual TLS-authorized adapter reports `has_game_fec()`; verified Go cold configure succeeds before bind, independent from CLI/environment requested grade. Existing explicit1 opt-in remains; explicit0 or invalid value restores original classified queue. Game2 and Game4 Off/server default unchanged; no Android/Windows claim. Existing same-epoch logical handoff retains its original mailbox until Stop; no forced reconfiguration. The proven actual grade here is Fixed6; other configured fixed profiles were not separately qualified. Effect is receive/source ingress admission, not a rate cap or FEC downgrade.

All arms no all-flow probe, same physical role masks per pair, original unrestricted symmetrical 100ms RTT, real 8 unlimited bulk TCP and exact 80 ordinary short request128B/response4096B, 2Mbps UDP192B and real gateway ICMP. Formal 40s, exact bulk/hash/EOF and short nonce, owned Stop, UDP offer/socket and sequence qualified. Actual native env true unset vs explicit0, server unset always and no Game gate. Fixed6 client160/server128 capacities unchanged. Original Game FEC constructor marker before real inbox bind; exact authenticated Fixed6 profile and M4 receipts. No production default bypassing key validation.

| Fixed6 direction/arch | short ≤2/5/8s OFF→default | overall p95/p99 ms | TCP Mbps | CPU s/GiB | UDP missing /52083; p99 ms | ICMP success; p95/p99 ms |
|---|---|---|---|---|---|---|
| x64 UP |78/80/80→79/80/80|1561/2237→777/2068|55.728→56.190 (+.83%)|317.378→315.503 (−.59%)|2→3;61.72→60.00|37→40/40;139/139→139/153|
| ARM UP |79/80/80→80/80/80|1312/2333→916/1374|190.806→190.968 (+.085%)|100.970→101.023 (+.05%)|0→1;58.79→57.70|36→39/40;116/119→114/115|
| x64 DOWN |80/80/80→80/80/80|283/1029→290/710|174.805→173.847 (−.55%)|109.608→108.263 (−1.23%)|56→61;59.008→59.101|40→40/40;108/110→106/107|

UP overall p95 improves 50.2% and 30.2%, relative to each same-runner explicit0. ARM p99 improves 41.1%; x64 p99 7.6% with one remaining >2s. Previous H3276 Game4 x64 opt-in p95 1865→358 ms, p99 4342→1312, ping 38→36/40 (not erased). This H3277 repeats UP benefit with no stable ICMP loss deterioration: both UP pairs success +3, x64 ping p99 +14ms single tail, ARM p99 -4ms. DOWN ordinary deadline success unchanged, p95 +7ms and p99 −319ms; no meaningful regression observed in this qualification.

| UP phase p95 ms | x64 OFF→default | ARM OFF→default |
|---|---:|---:|
| local connect |42.05→32.54|1010.87→12.52|
| request transfer |189.13→168.38|179.80→160.07|
| origin request FIN |149.00→8.65|4.90→4.39|
| response first |578.92→57.06|557.06→54.27|
| response complete |780.37→185.58|758.88→657.66|

Actual map witness:
- x64 UP client Middle early447, low admit786, activations130; Local3951/879/26; client refuse9631→2629 Middle, Local2988→4046; head capacity160, peak155→160. Actual source UDP refused0→3, eviction0. Original actual source FEC copied/planned374358/381197 (98.206%)→377027/383548 (98.300%), expiry1254→1223, parity offered−copied13→21. Slow runner shows pressure, but no grade/change or material repair regression.
- ARM UP Middle2039/4775/456; Local12283/2830/121; client refuse33097→14442 Middle, Local9923→12800, capacity160 peak142 both. Source UDP refuse/evict0; FEC 1031192/1032323 (99.890%)→1030533/1031435 (99.913%), expiry205→161, parity copied=offered.
- DOWN actual gate active: client Middle3551/288/116; Local103/156/25. Client capacity160 peak120 both; server capacity128 peak120 both with original admission; server source UDP refuse/evict43+9→54+5. Source server FEC 965583/969899(99.555%)→966144/969119(99.693%), expiry535→419, copied=offered. All six live maps stop invariant_errors0 consistent=true inactive/known0; no gate marker on server or explicit0 client.

Off cold negative-scope artifact17894717976 (x64 UP only, no causal comparison): actual true unset, no Game gate/actual FEC constructor, both cap128, 80/80 within2/5/8s, short p95 330/p99 1258ms, TCP157.83Mbps, UDP62/52083=.119%, p99 53.01ms, ping38/40 p99 111ms. This observes restored original scope, not a claimed throughput comparison with another runner.

Fixed6 evidence artifact17894803438 (x64UP), 17895146784(ARMUP), 17895485232(x64DOWN). All seven actual qualified legs complete successfully.
**Recommendation:** select the narrowly actual-FEC Game4 Linux client default with explicit0 rollback. No Game2/server/Off/Android/Windows extension, no parameter sweep. Only already-proven Normal and Game4 actual FEC source to independent integrating owner. No claims that all user ping losses, every FEC profile or physical devices are validated; no WAN rate cap or FEC reduction.
