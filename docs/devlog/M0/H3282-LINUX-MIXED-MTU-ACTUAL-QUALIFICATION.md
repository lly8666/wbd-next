# H3282 Linux mixed authenticated lease MTU actual qualification (2026-12-26 UTC)

Selected product **`5715585dd3c9738f6aac12fa77f8e6893c3c3043`**, exact native [build 51924040223](https://github.com/lly8666/wbd-next/actions/runs/51924040223), Linux x86_64 artifact 17903235818 / aarch64 17902624381. This dedicated branch is test/evidence only, not a product commit or release. Baseline immutable `0e9fa72486981273730217dc2af34055183e8489`. No physical NIC, Internet, mobile phone or Windows runtime inference from the Linux qualification.

**Result: all 16 actual mode/ISA scenarios passed the requested target-business qualification**, from 13 qualified records in [51924733973](https://github.com/lly8666/wbd-next/actions/runs/51924733973) plus the three targeted x64 fixture-only repairs in [51925120172](https://github.com/lly8666/wbd-next/actions/runs/51925120172). 3,830 real target UDP/DF probes, 2,534 exact application deliveries, 668 actual proper downstream ICMP3/4 responses with matching quoted five-tuple/next-hop MTU both on server LAN and origin, 628 correct local upstream EMSGSIZE with no packet sent into TUN/received at origin. All 3,830 target-specific pcap assertions independently rerun from immutable ZIP bytes; 48/48 bidirectional client-initiated TCP tests (131,101 byte upstream exact hash verified independently in origin app log + 196,613 byte independent downstream exact hash/EOF); 80/80 process Stops=0, every owned TUN/netns removed. No reported target retry or test packet omitted.

| Mode | x86_64 targets / app exact / down network PTB / up local reject | aarch64 targets / app exact / down network PTB / up local reject | Actual target pcap, TCP, routes, FEC and Stop |
|---|---:|---:|---|
| Normal Off | 239 / 163 / 39 / 37 | 239 / 163 / 39 / 37 | both PASS |
| Normal Fixed6 | 237 / 157 / 42 / 38 | 236 / 156 / 42 / 38 | both PASS incl. forced fallback |
| Normal Auto | 231 / 153 / 40 / 38 | 231 / 153 / 40 / 38 | both PASS |
| Game2 Off | 239 / 157 / 42 / 40 | 239 / 157 / 42 / 40 | both PASS |
| Game2 Fixed6 | 243 / 157 / 44 / 42 | 243 / 157 / 44 / 42 | both PASS |
| Game4 Off | 239 / 157 / 42 / 40 | 239 / 157 / 42 / 40 | both PASS |
| Game4 Fixed6 | 249 / 161 / 46 / 42 | 248 / 160 / 46 / 42 | both PASS incl. forced fallback |
| Shared mixed Normal Off / Normal Fixed6 / Game4 Fixed6 | 239 / 163 / 39 / 37 | 239 / 163 / 39 / 37 | both PASS |

Each real private routed namespace scenario concurrently holds three independently authenticated clients with configured outer MTUs 1460/1350/1280 and one shared Linux server TUN (mixed carrier in Shared); exact actual caps Normal Off 1389/1279/1209, Normal Fixed6/Auto 1375/1265/1195, Game Off 1373/1263/1193, Game Fixed6 1358/1248/1178, Shared 1389/1265/1178. Every target down/up includes each cap−1/cap/cap+1 and requested IPv4 total lengths 1346/1347/1348/1361/1400/1472 plus payload-size interpretations. All 48 normal origin pre-fragmented 1388 cases reassemble exactly. Full data receipt SHA, actual sender/receiver target time windows, TUN/physical LAN pcap and ICMP quote; no configured physical loss. Every 64 initial/new authenticated lease publication shows exact protocol242 /32 interface, cap/metric and generation. 16/16 same-installation reconnect reuses same lease with actual larger generation and authenticated server Health promotion. Both unaffected clients retain their exact original /32 and fixed global server TUN MTU. Final server-owned routes absent. Fixed6 true terminal profile6/applied1/pending=false and real Game authenticated M4 fixed6/off receipts checked.

## Forced residual user/admin same-device route (only isolated test)
After normal lifecycle qualification, the fixture swaps its exact owned low-MTU /32 for a higher-MTU static direct route on that same TUN, scoped only to small c. Each of four representative Fixed6 runs tests two overcap DF0 datagrams, two DF1 datagrams (cap+1 and 1347), and one origin 1472 datagram explicitly pre-fragmented into 1388 first fragment. **12/12 actual DF0 exact deliveries + correct client fragment witnesses; 8/8 DF1 actual origin ICMP type3/code4 with exact next-hop cap and matching LAN capture.** Normal each ISA: actual `oversize=5 df0_packets=3 df0_fragments=6 df1_sent=2 df1_denied=0 rejected=0`. Game4 each ISA: `df0_ip_fragments=6 icmp3_code4_kernel_sent=2 icmp3_code4_rejected=0`. This actually exercises native residual rather than only the new kernel lease MTU route. Foreign static route preserved at local Stop in all four; genuine remote dead-peer retirement witnessed in the two x86_64 cases below.

| Representative | Real remote elapsed after local Stops | Actual original server workers stopped | Route outcome |
|---|---:|---|---|
| x86_64 Normal Fixed6 | 88.477 s | a generation1, c generation4 | a owned /32 removed; c foreign static /32 unchanged; still-live b exact |
| x86_64 Game4 Fixed6 | 86.959 s | a generation5, c generation20 | a owned /32 removed; c foreign static /32 unchanged; still-live b exact |

The two explicit foreign routes were then removed by fixture ownership. A client process local Stop is not equivalent to server remote Health/grace retirement; other 14 scenarios test exact ready/new generation and final owned cleanup, not 90-second dead-peer behavior.

## Baseline and rejected first candidate
Frozen baseline [51922669058 artifact17902611423](https://github.com/lly8666/wbd-next/actions/runs/51922669058/artifacts/17902611423) had 231 Normal Fixed6 and 243 Game4 Fixed6 actual target probes, no owned per-lease /32, strict 64 and 53 violations respectively. Larger cap client passed; smaller Normal each had DF0 0/14 exact and DF1 zero correct (7 silent, 7 incorrectly returned global 1375), Game4 each DF0 4/14, DF1 zero correct (4 silent, 10 incorrectly returned 1358). Small b/c both modes also black-holed 1388-origin prefragmented 1472. All TCP and original Stops exact. This is demonstrated shared lease MTU mismatch without physical packet loss, not a CPU explanation.

Previous candidate `8e50ea34`, [51923294926](https://github.com/lly8666/wbd-next/actions/runs/51923294926), initial default mixed and normal prefragment tests all passed but four forced fallback groups all timed out on their two DF1 probes. Actual generated PTB was captured on server TUN, not on LAN/origin (local-source reinjection into Linux ingress); final H3282 local OUTPUT path corrects that. One Shared x64 first post-rejoin down 1177 packet genuinely timed out; old source event at 08:43:42.122s vs same-second authenticated Health-promotion log cannot time-order precisely. Final fixture waits exact new generation route and B Health readiness before business, both final Shared scenarios pass without retries. Background pcap read-tail incompleteness was a separate observer issue, not product.

## Audit provenance, CI limitations
[51924733973](https://github.com/lly8666/wbd-next/actions/runs/51924733973) remains red: 13 complete business modes each target violation=0, but earlier full-interface pcap captured unrelated bulk TCP traffic; aggregate 2,512 capture-only kernel drops. No claim of complete *all-packet* trace. All 3,123 target records have actual app/ICMP witness and precise timestamped original captured per-target tuple/fragment/quote on appropriate endpoints; original ZIP SHA256 digest and CRC independently verified and every target pcap re-evaluated offline with no missing target. Three x64 Normal/Fixed/Auto fixture groups failed **before business** because concurrent Go log output split the Rust OWNER_TAKE line; exact published route, original client native Ready and real generation owner/worker log still present. Corrected observer-only readiness and UDP/ICMP target BPF, [51925120172](https://github.com/lly8666/wbd-next/actions/runs/51925120172) ran only those three same-product modes: job SUCCESS, 707/707 target proofs, 0 target capture drops, all strict assertions true. No re-running the 13 completed qualified modes. This is actual requested target qualification, not a claim that the original red matrix was green.

| Original raw artifact | Modes used |
|---|---|
| 17902408307 | ARM Normal Off/Fixed6 |
| 17902278560 | ARM Auto/Game2 Off |
| 17902808954 | ARM Game2 Fixed6/Game4 Off |
| 17902942472 | ARM Game4 Fixed6/Shared |
| 17903610137 | x64 Game2 Off only (Auto prebusiness excluded) |
| 17903147246 | x64 Game2 Fixed6/Game4 Off |
| 17903535485 | x64 Game4 Fixed6/Shared |
| 17903565968 | final targeted x64 Normal Off/Fixed6/Auto |

Original artifacts retained in their associated Actions runs. Fixture commits `ac8db6e976b7c9f4e830fa51b4c11b255255a9f9` / `6c0b82f7123ccdf971a8c5f3001ab3fca3e586a6`. Product source unchanged; no deployment.
