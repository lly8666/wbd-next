# H3298 — Android x64 actual ordinary flow-fair uplink

## Frozen inputs and qualification

- Product exact `0be845f30a2a7ad0a0badbfdd8efd096e8a922f6`, immutable [native run 52041865583](https://github.com/lly8666/wbd-next/actions/runs/52041865583) 4/4 success, Android x64 and Linux x64 peer artifacts; production release/no test-probe exports, manifest and SHA verified.
- Single shared experiment branch `experiment/m0-h3298-uplink-fair`; fixture commit `e530a5a0022b92cc597f0d836a52a60c11b77d6c`. Original [52042673503](https://github.com/lly8666/wbd-next/actions/runs/52042673503) failed in **javac before any product or business leg**, both jobs; artifacts 17948373354/17948967377 retained. Only Java UDP size signature and full-length validation fixed; no product change/rebuild. Corrected [52042979743](https://github.com/lly8666/wbd-next/actions/runs/52042979743) **2/2 actual jobs SUCCESS, 5/5 full legs**, raw artifacts Normal Off 17949357089 and Game2 Fixed6 17949730150.
- Stock API36 x64 rooted emulator, ordinary app UID traffic (not a root-generated application), real active physical Network handle readback each cold leg, authenticated rank2, flow-fair/small=false. Same runner/AVD and exact binary within each crossover. Client A/B are explicit 00/10/11 for Normal Off, 00/10 for Game2 Fixed6; server fixed explicit A1/B1 Normal, A1/B0 Game, matching selected server defaults. Queue age=1 both arms and roles, raw packet stats=1; actual process env readback on both, no all-flow diagnostic probe, no outer rate. Actual server scheduler selector, actual carrier and true FEC grade verified. Game2 Fixed6 both lanes actual, Normal Off no FEC. All five complete sustained TCP SHA/EOF, matching bytes, native generation Stop, join readers and remove owned TUNs.
- 60-second formal receiver window, one unlimited TCP, two independent equal 2kpps 192-byte UDP bulk flows, 100pps 192B small and 1152B large UDP echo with exact seq/payload, 60 ordinary short transactions (128-byte request, 4096-byte validated response, half-close/EOF), 60 raw app ICMP gateway pings. No user WAN cap. Raw source tuple FNV-1a64 from actual app lease, IP protocol17, origin198.19.79.2 and actual local/destination ports identifies queue-age measurements separately for each UDP flow (not pooled size strata). All five arms offered ~100% of 252000 scheduled UDP packets; small/large exactly 6000 each, bulk 119999–120000 each. Generator >10ms lateness retained separately (see below); near-full app offer does not imply external path delivery.

## Actual traffic and CPU (formal receiver Mbps, not accepted bytes)

| Mode/client A/B | TCP Mbps | TCP formal/total bytes | small lost % | large lost % | bulk1/bulk2 loss % | ICMP received/60 | client CPU s / elapsed s | server CPU s |
|---|---:|---|---:|---:|---|---:|---|---:|
| Normal Off 00 |128.045|960339691/969064448|10.217|10.300|10.263/10.205|55|37.80/68.565|18.66|
| Normal Off 10 |138.057|1035427070/1067188224|9.183|9.017|9.696/9.630|56|39.93/68.531|19.99|
| Normal Off 11 |139.653|1047396504/1050918912|10.633|10.767|10.501/10.303|52|38.41/68.608|19.54|
| Game2 Fixed6 00 |45.672|342537252/344244224|4.617|4.467|5.311/5.279|58|46.30/68.560|22.24|
| Game2 Fixed6 10 |43.608|327062640/328089600|1.167|1.017|4.165/4.156|59|45.89/68.402|22.66|

CPU samples include startup/final drain; guest tick conversion typically 100Hz; raw ticks retained. Guest CPU busy pair / system+IRQ pair:
- Normal00 72.2/75.2 / 40.0/63.3%; 10 78.0/78.9 / 44.0/65.4%; 11 77.8/73.6 / 43.2/64.6%. Host max core 73.0/76.3/78.6%.
- Game00 90.9/91.2 / 63.7/85.8%; 10 89.4/91.5 / 64.0/86.4%. Host max 90.3/89.2%. Real pressure but not both guest cores fully saturated.
- Generator lateness >10ms small/large/bulk1/bulk2: Normal00 9/9/200/212, 10 2/4/28/85, 11 2/3/53/49; Game00 3/2/32/50, 10 2/2/35/25. Each flow offer comparable; timing disturbances are disclosed.

## Latency and actual deadline qualification

All ms. Deadline misses include unsent/unreturned (all low-rate offers complete) and returned echoes past deadline, not just latency of survivors.

| Mode arm | Small echo p50/p95/p99 | small 100/150ms miss /6000 | Large echo p50/p95/p99 | large 100/150ms miss /6000 | ICMP p50/p95/max ms | Short exact /60 | Short success p50/p95/p99 | Short 500ms miss |
|---|---|---|---|---|---|---:|---|---:|
| Normal00 |3.28/7.68/10.81|613/613|3.42/7.97/10.96|618/618|3.04/9.98/50.4|58|21/1015/1024|6|
| Normal10 |3.45/7.85/11.20|551/551|3.57/7.91/10.49|541/541|2.82/5.99/16.5|58|18/95/498|2|
| Normal11 |3.35/7.81/10.39|638/638|3.55/7.95/10.60|646/646|2.31/5.95/9.87|57|20/429/1011|4|
| Game00 |10.08/19.66/92.79|468/436|10.12/17.98/78.87|411/392|27.9/57.4/130|60|55/1021/1098|4|
| Game10 |9.91/20.06/98.91|293/264|10.00/18.02/78.76|204/177|15.9/45.4/74|59|53/253/1051|2|

Origin exact short responses: Normal60/60/60, Game60/59. Client success requires verified 4096 bytes + EOF; deadline includes failures. ICMP P99=max in these 52–60 observations.

## Source queue pressure and real sampled queue age

All source diagnostic samples consistent; sampled queue ages are upper bucket bounds of admitted-served packets, not a measure of dropped packet latency. Each row is independently actual FNV tuple, sample served count and p95/p99 ms.

| Arm | Client base cap/peak | Elastic refused/evicted | A attempts/replacements/refused | B activations/served | Small samples p95/p99 | Large samples p95/p99 | Bulk1 samples p95/p99 | Bulk2 samples p95/p99 |
|---|---|---|---|---|---|---|---|---|
| Normal00 |1056/1050|0/0|off|off|52:2.1/3.4|46:1.6/3.1|900:2.2/3.7|947:2.2/3.9|
| Normal10 |1056/1055|0/0|0/0/0|off|42:1.9/3.7|48:2.4/2.7|904:2.3/4.3|946:2.2/4.2|
| Normal11 |1056/1047|0/0|0/0/0|5/61|47:2.4/2.8|46:3.2/4.7|910:2.0/3.1|943:1.9/3.2|
| Game00 |128/128|6440/6811|off|off|41:11.0/14.0|44:6.0/7.7|859:8.5/14.0|835:7.7/12.0|
| Game10 |128/128|4336/5779|4850/514/4336|off|32:6.7/13.0|49:6.3/12.0|872:7.8/14.0|864:7.6/11.0|

Normal sample admitted=served (zero evicted) all target flows. Game00 sample evictions small/large/bulk1/bulk2=1/1/28/30; Game10=0/0/27/15. Normal B only 61 served while 252k admitted (negligible activation), no A action: do not infer efficacy or regression from arm variation. Server source Elastic refusal/eviction zero throughout. Source router total local/other full drops Normal134/233/433, Game6533/4386. Game primary UDP missing across all four flows exactly 13253→10116, closely matches source Elastic refusal+evictions 13251→10115; difference 2/1 packets (readiness markers also in mailbox). A unique actual witness 514 exchanges, protected tail1056, consistent=true, final pending0. Both high-rate flows remain equally treated. Actual Game2 Fixed6 client source_offered/parity_copied/recovered_candidate 527748/654931/23370→517281/644184/21785; server 107522/143831/550→102920/138213/456, actual both-lane FEC receipts, no profile change.

## Why Normal Off still loses ~10%: independent RAW TX stall evidence

Do not infer a software admission bug from the residual. All three Normal legs have **0 Elastic source refuses/evictions**, all sampled source items served; all primary observed small/large packets also return echo (5387/5382, 5449/5459, 5362/5354), so the large missing population is forward before origin, not reverse reply generation or app receive. Origin UDP InDatagrams delta 226210/227720/225755 dovetails with exact application receipts plus readiness/control packets. Both origin/guest UDP InErrors/RcvbufErrors/SndbufErrors/InCsumErrors=0; raw AF_PACKET RX drops=0 both ends throughout (Normal client packets257862/278409/270167; server1047597/1130420/1114809; Game2 client total340040/330401, server2373197/2331668). Actual host, server, origin qdisc dropped delta=0 all legs. This does not prove absence of all virtual-link losses.

Each Normal client leg logged **two independent `H3285_RAW_STALL_DETECTED`** events (age2004–2006ms, poll_writable=false, sndbuf229376, outq229376–230080), followed by true `result=reopened` with new_outq=0 and then `H3285_RAW_STALL_RECOVERY_COPY copied=1..2`. Source port44100 preserved, old fence drained, same active generation; final recovery attempts=2/reopened=2 for all. Exact per-sequence loss shows simultaneous large gaps among *all four* UDP flows around seconds 25–27 and49–50 (00),15–17 and41–42 (10),27–30 and52–54 (11). Example small=100 lost in seconds26/50,16/41,29/53; both high-rate flows=2000 lost in those seconds. Most losses concentrate around these stalls, not a permanently high drop rate. Remaining scattered loss and exact per-packet boundary after successful mailbox service but before origin are not resolved by this fixture; cannot assign every missing packet to RAW send/reopen solely from aggregate logs. In particular zero RAW RX socket overflow does not demonstrate each sent packet reached the receiver. Conclusive: forward ordinary data delivery gap under actual RAW TX no-progress/recovery, not A/B source pressure. No assumption about physical-phone or carrier root cause, no new trial.

## Selection boundary

Game2 Fixed6 Android uplink is a valid actual source-overload witness: A reduced small/large losses from approximately4.6%/4.5% to1.17%/1.02%, both dense flows improved ~1.1pp, ICMP tail and both echo deadline counts improved, throughput -4.52% with similar CPU. Source loss accountability near exact, actual A exchanges. Small sample p99 and short-success variation do not justify universal claims; important Game2 evidence complements actual Linux results.

Android Normal Off supplies authentic ordinary-flow-fair selector functionality and B's limited active path, but no sustained Elastic source pressure and no real A exchanges; B did almost no work. Do not select Android Normal A/B based solely on these fluctuating quality measurements; it cannot establish sustained effect nor repair of RAW stall. Any shared implementation rollout is an explicit extrapolation from Linux Normal pressure evidence and Android Game2 evidence, not proof that every Android mode, physical handset or ordinary flow has improved. No further jobs, no new branch, no product or default change in this fixture.
