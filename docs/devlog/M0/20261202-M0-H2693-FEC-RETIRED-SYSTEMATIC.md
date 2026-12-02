# H2693 — first systematic delivery after heavy FEC retirement

H2691 run46833630001 native x86/ARM PASS, three complete paired ZIPs verified CRC/API SHA256 and UDP sequence sets, both Stop. docs/evidence/M0/20261202-H2691-GAME-FEC-RX-OWNER-CLOCK-PARTIAL.json. Game2 invalid915→304/655→365, TCP47.03→50.59/47.00→51.87, UDP257→284/362→182; Game4 invalid69324→67966, TCP45.27→43.83, UDP172→152, CPU/outer32.15→33.03. Fourth job143298828889 still WSL stage3 import at inspection, no app result. No duplicate dispatch. H2692 governance/docs PASS. Retain clock correction, not all-mode performance PASS.

Original FEC_V2_BALANCED.md §4: retired heavy state does not prevent late first systematic delivery; late parity must not revive heavy. Fec2LiveRx rejects all retired symbols even unseen systematic, including same-turn retirement. H2688 Normal matched offer Linux retired rejects16336/20930, zero capacity/codec errors; H2691 Game4 ~68k invalid not proven all retired. Aggregate invalid cannot prove recoverable UDP count. W11 early retirement failed; H2676 parity credit mixed/withdrawn; neither retried.

Replace existing retired BTreeSet with BTreeMap of delivered u16 and known actual_k. Late first authenticated source within existing reorder span returns original frame immediately and sets delivery bit; previously output source, out-of-k, late parity still rejected. No heavy state resurrection, queue, owner, retry, expiry extension, controller or wire/TLS/PN change. Decoder candidate vs TUN write boundary unchanged. Regression covers same-turn age retirement, two unseen sources, repeated sources, late parity, known k, zero stored heavy state; existing tests retained.

Qualification: [w3-fec-retired-source] Normal Fixed Maximum and Game4 Maximum two counterbalanced replicas each 90s static GE20/400ms/50ms UDP5M + TCP25M each direction. Frozen Windows20d18e53 both arms, Linux B H2691 b0c36bad artifact15581366395 already produced by successful native x86 job in run46833630001; C new native build. Native x86/ARM and FEC live RX tests. Exact app sequences/TCP hashes/EOF/Stop, CPU/outer/business, FEC counters. Auto shares code but separate runtime and Windows candidate unverified. No re-run H2691, no main merge. New source NOT_RUN.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","fec-fixed","fec-auto","game-fixed-fec"],"reason":"Restore original late first systematic delivery after heavy FEC retirement, existing bounded dedup state, no wire changes."}
```
