# H3299 — Android actual delayed Middle retrans, two weak-link UP pairs (explicit experiment)

## Immutable execution and scope

- Exact combined source `a854de6547c311d3a0f3aabc355973eb901605a0`, [native 52052142823](https://github.com/lly8666/wbd-next/actions/runs/52052142823) 4/4 SUCCESS; Linux x64 peer 17953600644, Android x64 17952412877, Android ARM64 17952278528 (compiled, not physical-device tested). No-probe production release feature manifests and artifact SHA verified. Android fixture commit `80279f98e409577ad2a35300427a9576e560fbda`, sole experiment branch `experiment/m0-h3299-delayed-middle-retrans`. No default change, no repeated business run.
- Actual [52052925521](https://github.com/lly8666/wbd-next/actions/runs/52052925521): official 1/2 workflow jobs SUCCESS. Normal Off raw artifact 17952264833, Game2 Fixed6 raw artifact 17953531927. All four actual legs passed ordinary app workload SHA/EOF, native FEC/Stop/owned TUN removal. Game2 job summary rejected the copy0 START due to a concurrent Go logging line inserted in the middle of Rust `carrier=game2`, not because of product/traffic failure. Original failure retained. See independent raw reconstruction below.
- Same stock API36 x64 emulator and runner within each 0/1 pair, actual active physical Network readback before each leg, ordinary Android app UID, native Root CLI, two actual Game lanes where applicable, authenticated flow-fair rank2. Peer explicit0 observation in both arms, client explicit0/1; actual both process /proc env receipts. One unlimited TCP, 100pps exact 192B UDP voice echo, 200pps exact 192B independent UDP (both 6000/12000 offers), 60s formal receiver window, 60 ICMP to real lease gateway. Full accepted TCP bytes may arrive after formal window; distinguish exact total from formal bytes. No fixed rate cap.
- Actual owned host TAP and server-veth root netem queues installed after the live native app sockets were ready, before workload gate/actual data. Strict readback each direction delay 0.2s, GE5/GE20 p0.0144118/0.0710714, r=.25, 1-h=.9, 1-k=.001, limit262144, no rate. Each queue showed actual forwarded/dropped packets. **Fixture boundary:** m0droids0 is the bridge ingress toward server and also carries origin→server LAN responses; that extra LAN return leg is shaped too, consistent with ~600ms app UDP echo versus ~400ms gateway ping. Not a pure routed-underlay RTT on the entire end-to-end application path. Same topology for 0/1; do not directly compare absolute app echo RTT to Linux routed fixture. No claim of synchronized one-way delay.

## Actual application outcomes

| Mode/arm | TCP formal Mbps | TCP formal/total bytes | Voice primary loss /6000 | UDP bulk loss /12000 | Voice echo returned/6000 | Voice RTT p50/p95/p99 ms | Gateway ping returned/60, p50/p95/max ms |
|---|---:|---|---|---|---:|---|---|
| Normal Off GE5 0 |10.609|79,567,269/88,752,128|327 (5.450%)|638 (5.317%)|5233|600.593/601.195/1030.616|52,400/400/831|
| Normal Off GE5 1 |7.018|52,637,791/58,474,496|306 (5.100%)|590 (4.917%)|5286|600.568/601.108/1030.581|52,400/401/829|
| Game2 Fixed6 GE20 0 |27.501|206,255,824/214,286,336|108 (1.800%)|194 (1.617%)|4734|601.263/609.652/616.751|60,401/418/427|
| Game2 Fixed6 GE20 1 |44.626|334,696,300/343,932,928|42 (0.700%)|67 (0.558%)|4755|602.496/610.915/615.763|59,408/422/425|

All four full TCP exact byte/hash/EOF verified; formal TCP Normal -33.84%, Game2 +62.27% in this single pair each. App UDP offer identical all arms, >10ms generator lateness 0 except Game2 ON bulk=1; max lateness <=11.635ms.
 
## Actual H3299 copy receipts, same original TCP admission

| Mode/arm | Original copied packets/inner bytes | Actual copied-original DATA retrans packets/inner bytes | Extra retained/scheduled/dispatched/receipts/actual-copied | Actual extra bytes / original copied inner bytes | Due delay min/mean/max ms | Peak pending packets/capacity bytes |
|---|---|---|---|---|---|---|
| Normal0 |76477 / 97,809,255|4087 / 5,227,273|0/0/0/0/0|0|—|0/0|
| Normal1 |50618 / 64,735,414|2904 / 3,714,216|2904/2904/2904/2904/2904|3,714,216 / 5.738%|20.000/20.090/21.903|32/40928|
| Game2 0 |179045 / 223,445,774|6780 / 8,461,440|0/0/0/0/0|0|—|0/0|
| Game2 1 |286898 / 358,042,922|776 / 968,448|776/776/776/776/776|968,448 / 0.2705%|20.002/20.462/21.715|61/76128|

Both real ON arms every retained retrans became exactly one actual accepted extra source receipt. All `retained_consistent`, `scheduled_consistent`, `receipt_consistent` true. Pending/cleared/cap_blocked/not_copied=0 and no extra discharge in actual OFF arms. FIFO cap512 packets/1MiB retained (not a fixed throughput budget). The ratios are descriptive actual inner source bytes, not a configured hard ratio limit or physical outer FEC byte ratio. No extra TCP state machine admit; extra source uses existing carrier/current FEC, fresh independent wire records. Real original Middle bulk flow stop: Normal0→1 bytes_retrans 5,014,749→3,563,208, total_retrans4089→2905, timeouts2→1, DSACK duplicates300→2907, recoveries58→73; Game2 bytes_retrans8,111,272→928,096, total_retrans6782→776, timeouts1→1, DSACK78→785, recoveries41→64. ON duplicate ACK observations do not mean extra application bytes; TCP exact hash and complete EOF remain.
- Normal server actual observe0 both, original source113/113; copied originals retrans1 each, no extra.
- Game2 server observe0 both, original122/115, copied-original retrans8/1, no extra.
- Game2 actual FEC applied both client/server `lanes=2 mode=fixed profile=6`; client source_offered/parity_copied/recovered_candidate 204247/254718/8452→307414/389348/10943; Linux server 70428/92183/12531→88745/114935/17281. No alteration of FEC grade. Normal actual Off.

## CPU, real underlay and source pressure

| Mode/arm | Client/server process CPU sec (sample elapsed) | Guest two-core busy % | Guest system+IRQ % | Host max core busy % | Qdisc toward client sent/dropped (loss %) | Qdisc toward server sent/dropped (loss %) |
|---|---|---|---|---:|---|---|
| Normal0 |7.69/3.62 (67.93)|8.7/15.6|5.4/11.3|22.0|33263/1596 (4.578)|101766/5435 (5.070)|
| Normal1 |6.40/3.15 (67.63)|5.8/11.6|3.4/8.1|18.7|40850/2204 (5.119)|80307/4315 (5.099)|
| Game2 0 |24.10/9.51 (67.44)|39.7/45.1|29.6/40.7|47.2|289111/72742 (20.103)|756668/189698 (20.045)|
| Game2 1 |34.56/12.32 (67.73)|59.8/60.8|44.6/55.8|60.7|359996/89646 (19.937)|1142766/285243 (19.975)|

Qdisc loss denominator sent+dropped, not application losses; final queues zero backlog/qlen. No CPU saturation. Normal both no actual H3285 RAW stall/reopen, source shared capacity1056 peak111→57, Elastic refusal/eviction0 both, all RAW socket drops 0. Game2 source capacity128 peak128 both, Elastic refusal1→3, evict0, Middle/Local refusal104/54→351/138; server queue peak54→49, refusal/evict0. All actual Game2 per-lane RAW RX socket drop0, Normal client/server raw drop0. Qdisc actual drops are injected underlay/fixture queue drops; not inferred from RAW RX socket counters. One pair only, GE random realization not a guarantee of identical per-packet loss; Normal reverse qdisc observed 4.58→5.12%; forward 5.07→5.10. Game2 both directions ~20%. Full CPU data and actual raw qdisc receipts in archived ZIP.

## Game2 official job summary failure reconstruction (no rerun)

Game2 copy0 client genuine raw log exactly:
```
H3299_DELAYED_RETRANS_START carrier=game2026/12/27 03:52:23 V4_PUBLIC_ANDROID_POSTAUTH_STAGE role=client phase=UID_PRECHECK outcome=begin elapsed_ms=0
2 role=client enabled=0 generation=3
WBD_DUAL_RUST_TCP_OWNER_TAKE logical_generation=3 generation=3
```
The Go line interleaved into the Rust line. Strict parser saw carrier `game2026/12/27` and rejected only aggregate witness. Raw concatenation around this one concurrent log emission yields exact intended `carrier=game2 role=client enabled=0 generation=3`; independent evidence: actual process env 0, actual carrier Game2 Fixed6 two lanes, original STOP enabled=false with zero retained/dispatched/extra, all accounting consistent, actual netem readbacks/drops, full app and origin byte/hash/EOF, paired session native Stop generation3 with both reader joins and owned TUN removed. No inference from another runner/arm, no changed log/artifact, no removal of business failure. Game2 ON officially VALID actual activated. Thus 4/4 actual functional legs from preserved raw evidence, original workflow remains 1/2 PASS due to a readback parser issue. 

## Selection

H3299 **cross-platform functional Android proof** on stock actual x64 for Normal Off and Game2 Fixed6: correct explicit 0/1, exact original DATA retrans copied receipts, one delayed extra after ~20ms, real FEC mode, no duplicate TCP admit, complete Stop. Normal Off one actual pair has material throughput regression despite modest UDP loss improvement, no measurable CPU pressure; Game2 Fixed6 one actual pair has material throughput improvement and lower UDP loss but more CPU and 1 additional missed ping. This does not override larger Linux/Windows evidence or justify a default. Android ARM64 compile passed; phone vendor hardware, other modes and physical cellular not verified here. No extra runs requested or performed; retain explicit optional behavior only.
