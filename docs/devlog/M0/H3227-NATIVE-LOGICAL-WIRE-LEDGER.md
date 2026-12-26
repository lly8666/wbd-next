# H3227 — actual native client outer L3 copy ledger

Date: 2026-12-26 UTC. Experimental branch only; no production/default/package release. Base H3223 91f42b825015d68ebb7391efe45e19d1ae5f9918. User's objective is smooth mixed client uplink, not arbitrary throughput inflation. This observer does not shape, alter FEC grade, add slots, change authentication, or infer remote delivery.

## Implementation and boundaries

- Optional `WBD_H3227_WIRE_OBSERVE=1` per-authenticated logical client TX, not host/NIC or shared ring, disabled by default. `ScopedWireLedger` charges exact L3 header+immutable wire bytes after accepted raw sendto/scatter or irreversible AF_XDP publish; counts uncertain possible copies separately, at planned L3 size; no accounting for definite uncopied suffixes. Includes IPv4/IPv6 data, repair/parity, presentation ACK/SACK, and actual game multi-lane group publication. XSK accepted copy does not imply remote receipt; Ethernet wire framing excluded.
- Normal driver route replacement inherits same ledger. Game scopes share one ledger across lanes and authenticated replacement. Final design binds each cold driver to the existing `NativeTcpLogical` same epoch/lease, preserving shared counters during Normal/ Game physical generation handoff; only logical Drop reports cumulative counts after existing owner retirement. Non-dual Normal fallback independently reports driver Stop. No new locks in hot path when disabled, only optional OnceLock check.
- Existing exact live flow state and Stop ownership unchanged. The code supports authenticated logical generation handoff, but these tests hold rotation at 0; live rotation accounting and real Android phone traffic are not experimentally proved.
- Separate prospective relay budget experimental branch, not part of this observer result.

## Exact synthetic real peer driver evidence

[51876496313](https://github.com/lly8666/wbd-next/actions/runs/51876496313), source fdffff0f4fd2087f9bf126ef59944bf6f896e9f1, both native x64/ARM. Real isolated veth TX-to-independent peer Ethernet capture with no imposed loss or capture drops; RAW and AF_XDP IPv4 and IPv6 scatter, IPv4 per-packet, pure ACK, actual same-ring two-lane Game group. Both: **16 actual frames / 4960 L3 bytes / zero uncertain**, peer PCAP independently matches exact L3 fields and per-port counts. Driver fixture synthetic frozen records, not protected native business. Unit contracts verify accepted prefix, uncertain separate, uncopied suffix ignored. Artifacts x64 17883499710, ARM 17884440180. Final source changes attachment from optional Arc to OnceLock logical owner and includes independent ledger isolation unit; actual native builds below passed.

## Final native build and actual mixed traffic receipt

Final observer product source `1c1098947468357cd092e9a6fc7fdd860b4953a6`, [51876702951](https://github.com/lly8666/wbd-next/actions/runs/51876702951).
- 4/4 native builds Linux x64/ARM and Android x86/ARM APK/native. Linux independent ledger unit and original suite pass.
- 4 independent same-runner crossed OFF/ON jobs / 8 actual business legs all pass: 4 TCP upload, 2Mbps UDP, same gateway ping10.66.0.1, physical up50/down250Mbps RTT100 GE20, full Fixed6. Exact per-flow bytes/hash/EOF, offered and received UDP accounting, receiver socket drops0 and owned Stop. One cumulative logical receipt only client ON; server and OFF no receipt. Frozen artifacts.

| mode / arch | TCP receiver window OFF→ON Mbps | CPU seconds/GiB OFF→ON | UDP loss OFF→ON | ON actual accepted packet/L3 bytes |
|---|---:|---:|---:|---:|
| Normal x64 |27.936→28.265|103.22→100.73|7.993→6.645%|501047 / 575614448|
| Normal ARM |28.079→28.211|147.06→144.62|9.126→9.212%|495449 /566358589|
| Game4 x64 |16.497→16.512|202.00→197.72|2.388→2.536%|1540358 /1611857587|
| Game4 ARM |17.565→17.247|293.75→294.56|3.784→3.781%|1580805 /1671069864|

All four ON uncertain packets/bytes=0. The ledger covers full logical lifetime including setup/tail, not only the 40s formal data window; do not divide full-lifetime bytes by 40s as a measured in-window rate. Up qdisc actual combined GE+overflow 47.95–49.38% Normal, 78.64–79.85% Game4. Distinct large redundancy demand is measured, not just a fixed assumed multiplier. Observer is not a bandwidth-control fix or throughput improvement. Paired CPU/GiB changes small/mixed, ping and UDP varied naturally under GE. Raw artifacts Normal x64 17884675225 / ARM17883654049, Game4 x64 17884441711 / ARM17883749624.
