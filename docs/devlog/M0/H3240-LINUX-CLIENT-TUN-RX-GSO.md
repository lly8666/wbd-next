# H3240 — Linux owned client Normal TUN RX GSO opt-in

Independent experiment `experiment/h3240-client-tun-rx-gso` based on H3232 `2cff6e1bad8ea9f6956af0410e0eea39d8885577`. Exact tested source `5c60d8da48695cda281ac9eaf449710a917c7fc6`, [Actions 51881965298](https://github.com/lly8666/wbd-next/actions/runs/51881965298). H3238 isolated kernel oracle is separately recorded and not substituted for real WBD business.

Opt-in WBD_H3240_TUN_RX_GSO=1; default unchanged, Linux owned auto-IP client Normal VNET only, explicit cold Rust FFI; no Android/Windows/Game or production default. Go requests only TUN_F_CSUM|TUN_F_TSO4, bounds owned interface gso_max_size=65535 and reads back, no TSO6/UFO/USO/ECN. Platform validates owned VNET10 ABI and partial pseudo-header receipt, normalizes TCPv4 GSO and ordinary partial TCP/UDP to standard independently checksummed datagrams, including sequence/length/PSH/FIN, odd tails; no external checksum/auth/FEC change. One raw buffer/cursor, at most eight existing logical scratch slots per reader turn, pending payload carried without further fd read until drained, each expanded packet separately admitted with old WorkMeta/credit; original logical owner unchanged; route generation change retires carry. Positive unit both native platforms (45-segment carry, checksum, seq wrap, partial NONE), Go exact dual-native build both success.

## Real Off8 unlimited same-host results

Two architecture jobs160404951681 ARM on-first artifact17886064371, 160404951686 x64 off-first artifact17885969674. Both pairs passed, 4 actual business legs, exact per-flow bytes/SHA/EOF/owned Stop, UDP real offered 2Mbps, no UDP/socket loss, gateway40/40, real no-rate bidirectional qdisc100ms RTT and GE0; no external queue limit hit, no client A4 helper, no other trial gate or local relay combination. The cap/rejected counters below are actual, not inferred.

| Architecture | GSO | TCP receiver Mbps | CPU seconds/GiB | Reader CPU sec (whole session) | Raw successful reads | Logical packet count | GSO reads | GSO logical segments | Partial TCP/UDP | Carry turns | Max seg/read |
|---|---|---:|---:|---:|---:|---:|---:|---:|---|---:|---:|
| ARM64 |0|1133.315|14.1209|5.5592|4,333,241|4,333,241|0|0|—|0|1|
| ARM64 |1|1195.934|13.4117|4.3182|311,694|4,568,203|255,001|4,511,510|4557/52084|441,748|48|
| x64 |0|963.447|15.4498|5.0816|3,695,952|3,695,952|0|0|—|0|1|
| x64 |1|988.319|15.0168|4.0799|292,616|3,788,986|236,862|3,733,232|3618/52084|357,009|48|

Both candidates raw rejected=0 and retired=0, logical_valid equals logical_segments, actual packet generation proven by positive GSO. Successful reads exclude speculative EAGAIN, not total syscall count. Reader CPU −22.33% ARM/−19.71% x64 despite logical output increase. Receiver +5.53%/+2.58%, CPU/GiB −5.02%/−2.80%. Client main M4 owner still ~97–98% in all four legs (39/40 samples ≥95%); demonstrates reader improvement, not unlimited parallelism. Whole-session tail slightly changes (~52.2→52.5MB ARM,50.2→50.7MB x64); no claim tail eliminated. No rate cap, no FEC mode except Off, no physical NIC/Android/Windows. Server helper jobs ARM18→20, x640/0; paired benefit does not prove helper causality.

## Hardened product handoff (not yet tested)

Exact product source `83a0db9fc51c54f58bce7f101a04c1f44c0f946b`. Cold rxGSO-only IFF_TUN_EXCL guarantees no existing TUN alteration. Rust bind rejects Server/Game/nondual and again checks actual owner scope; existing ABI remains. Metadata rejects categorized, first bounded numeric diagnostics and conservative rejected logical estimate; unsupported deferred checksum/GSO causes immediately visible fail-closed shared owner/NativeTcpLogical abort, requiring cold restart without opt-in rather than toggling while live partial records queued. Ordinary complete malformed datagrams retain original rejection path. Unit test additional rejection classification. Updated Go overlay manifest; no new workflow dispatched for hardened candidate. Parent integration H3243 planned to validate hardened product combined with independent H3239; do not claim hardening or combined behavior passed from old frozen run.

No new default, no production promotion. Keep architecture scopes and per-mode qualification.
