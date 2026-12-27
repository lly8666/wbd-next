# H3305B Android uplink RAW credit: independent relay (B) and cold SO_SNDBUF (C)

**C is the only positive selection from this round. B should remain off.** The C arm raised actual kernel effective send buffer 229376→524288 bytes (requested 1048576, real clamped readback). One baseline real RAW full-queue stall/reopen disappeared, engine and FD had no pressure/short/zeroEAGAIN and all copies positive, formal TCP +75.8%, voice loss and tail enormously improved. B still had three real RAW full-queue stalls on each arm, reduced some queue refusals and extreme p99, but slowed TCP and materially increased logical retransmission and unit CPU. Neither experiment establishes a device-universal fix. All four complete business/Stop. No additional action or repeat.

## Source and scope

- Corrected source `a1cfe0825966eac07308808fa15601035a2e37f4`, Android exact signed x64 build 52129083170, Linux exact x64 build 52129083131; workflow `95ac23dca05e69abdffb8ca411f9cf4dd47d3ea8`, actual [run 52130065536](https://github.com/lly8666/wbd-next/actions/runs/52130065536), job C161194557534 and B161194557813 both SUCCESS. Exact product artifacts SHA256SUMS/source/prod-release/no-test-probe gates passed; archived source product-inputs-current/replayed logs byte-identical in both artifacts (crates tree 118e7fd7332cbf8800479f2a1daab940716c378b). Downloaded archive SHA256 independently matches Actions digest.
- B artifact 17984861372 SHA256 `4b87e21f7d9a58f1dc0c4bd574a2f6417a20a753670807bb645adf03fd63d622`, order0→1. C artifact 17983798855 SHA256 `30f5ff27d57b8038b06caff2ed56e3baaa9942f083019afb6872d0c8f8cda2d6`, order1→0. Each within its independent stock Android API36 x64 AVD/runner, two actual owned generation1 sessions, ordinary-app 60s single TCP UP maximum, 100pps 192B echo UDP + 200pps bulk UDP and 60 Ping. All four actually offered 6000/12000 UDP. Both endpoints actual Fixed6 profile6 applied, no pending. Android true RAW and server L4 AF_XDP copy mode (slots256 actual_zerocopy0), flow-fair, no fixed rate. The explicit selector env was read from running processes: Android RAW_CREDIT=1 all, RELAY/SNDBUF both0 for baseline, only selected gate1 candidate; Linux server all0. H3299=0, RX_PACKET_STATS=1 both. Never combine B and C, no cross-run baseline subtraction.
- Host TAP/veth bidirectional 200ms + GE20 root prio exact outer TCP IP filter, no rate; real server LAN bypass unshaped pfifo zero drops in all arms. Confirmed both netem/filter active-final receipts, no origin ACK/data contamination. All four full TCP hash/byte/EOF success, both owned readers joined/TUN removed.
- Prior H3305 report [cc8baad9] established A1-alone tail compromise. This round isolates added flags relative to A1, not old A0; C actual RAW_CREDIT=1 had zero limiter activation and allcopy. A direct RAW_CREDIT=0+C separate validation is required before stating that pure C-alone has been tested; no such run here.

## Business and CPU (baseline0→candidate1 in each independent A/B)

|Metric|B relay|C cold sndbuf|
|---|---:|---:|
|Formal delivered TCP Mbps|6.30728→4.97631 (−21.10%)|7.40956→13.02746 (+75.82%)|
|Formal bytes|47304574→37322359|55571713→97705937|
|Terminal exact bytes|49692672→39436288|57425920→103809024|
|Bulk-only retrans/first payload bytes|2071804/49692673→6370263/39436289|1101404/57425921→598009/103809025|
|Logical retrans ratio|4.16923%→16.15330%|1.91796%→0.57607%|
|Bulk RTO / DSACK|8/624→11/4321|2/195→1/255|
|Voice missing / 6000|392→247|1369→109|
|Voice echo received / 6000|5555→5705|4570→5819|
|Voice p50/p95/p99 ms|402.10/3395.87/5525.06→403.73/2633.54/3623.06|401.30/15506.82/17406.62→400.91/421.01/437.92|
|Voice >1s/>2s/>4s|607/495/211→823/482/15|619/604/574→0/0/0|
|Voice max ms|6042.20→4149.36|18026.65→910.89|
|Bulk UDP missing / 12000|844→654|3279→256|
|Ping returned / 60|56→55|53→54|
|Ping p99 ms|4488→2550|2698→425|
|Android CPU raw ticks (~100Hz)|1255→1316 (+4.86%)|784→1072 (+36.73%)|
|Android CPU sec/GiB formal (~100Hz)|284.87→378.61 (+32.91%)|151.48→117.81 (−22.23%)|
|Linux absolute CPU sec (HZ100)|4.91→4.88|3.52→5.18|
|Linux CPU sec/GiB formal|111.45→140.39|68.01→56.93|

Bulk retry ratio excludes auxiliary short flow port45912 and uses actual sender `H3299_MIDDLE_TCP_STOP dst=45940`; denominator `bytes_sent-bytes_retrans`, hence slight differences from summary all logical. Full hash witness:
B0 `951676d944fa489ade1837a37e7f7cf5a840e8282c9cf6415001204e4d97ce0b`; B1 `262d72dc8cc19d27a9e27a77172c3905ea502599d7d816d46c91fdaf46c18f19`; C0 `60573e75811c0cadb241c7838eb959ee98d525f224b7721e638d78920cbdec40`; C1 `aaf6ef53d08eb7c182a214a15aa2879123c3cf380e673536a8835394407510d4`.

CPU samples are error-free 2s raw counters, inclusive setup/drain; B0 40 samples/78.628s, B1 36/70.920s; C0 38/72.970s, C1 35/67.684s. Android actual USER_HZ not independently measured: raw ticks primary, seconds approximate 100Hz, relative comparable same AVD. Absolute CPU does not decrease for C; cost per delivered GiB does. Host per-core mean busy B0 18.7/22.2/20.6/21.8%, B1 19.8/23.1/22.5/23.0%; guest 16.9/25.4→17.7/27.1%. No >=95% B intervals. C0 host mean15.6/18.5/18.8/19.9, C1 18.4/21.6/21.1/22.9%; guest 10.6/16.7→12.4/25.8%; C0 host 1 each and guest1 each >=95% across 37 intervals, C1 none across34. Sporadic steal (guest peaks ~25–38%) and runner variance remain, no sustained saturation explains tail. Do not conflate 2-second process/host samples with exact per-thread residency.

## Actual M4, FEC, receiver and work credit

|Android generation1 lifetime witness|B0→B1|C0→C1|
|---|---:|---:|
|Engine submitted/copied|135296/131393→126081/123116|139791/135831→237817/237817|
|Engine noncopy|3903→2965|3960→0|
|Engine actual/backpressure turns|27596/635→27696/538|25082/513→32081/0|
|Engine active/limited/zero turns|95228/33148/18994→97545/36209/19383|88803/32273/21422→98359/0/0|
|Engine blocked native inputs / waits|3614/18994→3727/19383|3798/21422→0/0|
|FEC source actual accepted / not_sent|58845/1396→55005/1053|60966/1362→104357/0|
|FEC positive repair copied|72536→68100|74852→133450|
|TCP M4 copied / not_proven copied|41757/975→37472/433|47263/1046→86131/0|
|Work credit peak / capacity|1056/1056→1056/1056|1056/1056→114/1056|
|Work refused UDP / evicted|671/43→52/22|3936/253→0/0|
|H3285 attempts/reopened|3/3→3/3|1/1→0/0|
|RAW AF_PACKET RX packets/drops|57334/0→78562/0|52876/0→81196/0|
|Linux server AF_PACKET RX packets/drops|108093/0→102582/0|112017/0→194238/0|

All engine floor_nonpipeline=0, pending work0 at Stop, both endpoints H3271 early0 and TCP ingress full0. Queue refusal/eviction occurs in other class, not H3271. No dwell samples logged, do not infer exact per-packet dwell. Engine backpressure is turns not packets. FD aggregate attempted/copied matches engine submission/copy in these actual legs. FEC source non-send, M4 TCP non-proof and engine noncopy are distinct layers: do not sum as disjoint loss. Server real positive source/repair B25921/34991→37129/48699; C23941/32375→38440/50307. Server engine actual submitted/copied B60923/60922→85839/85838, C56327/56326→88758/88757; actual server TCP M4 copied114 each with nonproof0. Server detailed FEC candidate proof unavailable (probe not enabled), do not infer recovery gap using mixed raw packet counters. Same scope no receiver hard ingress failures.

Outer-only formal qdisc egress packets/drops client→server B107767/27774→102264/24652, C111672/27554→193947/48076; reverse B56980/14099→78198/19668, C52520/12854→80853/19991. LAN bypass real packets B10568→10944 and C10048→14479 all drops0. Formal qdisc vs generation lifetime counters are not directly subtractable.

## B: true fresh relay grant, but not quality/efficiency selection

B1 `H3305_RAW_RELAY_STOP enabled=1 eligible=1 limited_turns=36365 zero_turns=23440 granted_bytes=191831325 accepted_bytes=8314859 carry_packets=1751`; B0/C0/C1 and all Linux server relay0/eligible0 counters0. The cumulative grant sum is not delivered bytes or extra capacity; accepted is fresh-owner grant consumption, not ACK; only ~4.33% of cumulative issued payload bytes consumed owing to repeated grants/remaining semantics. Actual use, not dormant.

All B0/B1 initial/reopened RAW SNDBUF actual229376 with requested0, apply_ok1 and no change, so no buffer confounding. Both had three genuine full-queue H3285 reopens: base old outq231232,229376,229248, candidate228544,230016,230144, always new outq0 and drained old fence, real post-open copy B0 29/28/15, B1 17/17/17. FD close IDs recycled, do not merge distinct fd incarnations by fd number. B0 FD aggregate attempted135296/copied131393, partial589, zeroEAGAIN635; B1 attempted126081/copied123116, partial501, zeroEAGAIN538. B1 reduced UDP loss and severe long-tail but >1s voice count rises 607→823, p99 still3.6s, both full ingress; TCP retry ~4× and unit CPU +33%, three hard stalls unchanged.

## C: actual kernel buffer intervention, no actual RAW credit limitation

C0 `H3305_RAW_SNDBUF_COLD generation=1 role=client fd=15 reason=initial enabled=0 requested=0 before_effective=229376 after_effective=229376 apply_ok=1`; same capacity on replacement fd19. C1 `fd=15 reason=initial enabled=1 requested=1048576 before_effective=229376 after_effective=524288 apply_ok=1`. +128.57% actual effective capacity (not 1MiB; kernel clamped). No replacement in C1, so candidate replacement capacity remains unexercised. Pair causal state EXERCISED, explicit gates correct. 
C0 original fd15 real attempted120349/copied116603, partial584, zeroEAGAIN506, limited32157, blocked21390, min_grant0, readiness18912, reopen505, grows945, end_limit1 blocked1. Actual stall readback 21 samples age2005ms, false POLLOUT, outq228928B, sndbuf229376. Reopened fd19 outq0, copy17; final fd attempted19442/copied19228 partial6/EAGAIN7, limited117, blocked33, end32. 
C1 initial fd only attempted/copied237817/237817, partial0, zeroEAGAIN0, limited0, blocked0, min_grant32, checks0,reopens0,grows0,error_probes0,end32 blockedfalse. Engine active98359, **limited=0, zero=0, blocked input=0, waits=0**, all actual submitted=positive copied. Therefore actual A1 control did not constrain the candidate in this pair; corroborates cold capacity effect; still not a direct credit0+C validation.

C0 formal sec25–43 shows severe sustained near-zero UDP/TCP delivery: sec25–43 voice counts50,18,13,9,6,6,8,9,6,12,7,7,4,4,2,0,3,1,0. sec44 burst535 with bulk547 at offered100/200pps, evidence accumulated queue. 60s formal tail many sub0.1MB TCP sec, terminal eventually exact. C1 voice bins after startup sec1–59 all >=93; bulk similarly near200, TCP all60 receiver bins positive. Native live C0 tx115715 at15:31:26, only116581 at15:31:41 (15s tiny growth), next real stall detection/reopen bracket15:31:41–46 and 119332 positive at15:31:46; C1 throughout native positive increases until drain, no RAW stalled event. C0 >1s voice619/max18.0s and Ping >1s seq29/30/40/43/44; C1 no >1s voice or Ping. Host netem-release ZIP mtime C0 15:31:02/C1 15:29:12 coarse2s, guest LIVE 5s, independent clocks no exact sequence wall-time join. RTT sorted only no sequence association; cannot assign every high RTT to exact queue. Actual native stall observation starts after >=2s true hard EAGAIN/full queue, preceding slow progress covers longer than that threshold, and work queue transitions 1056/3936/253→114/0/0. This is coherent quality/driver/queue evidence, not merely throughput.

## Selection and limitations

B relay is not selected (fails throughput/logical retx/unit cost and leaves stalls). C cold capacity is strong evidence for a narrowly scoped follow-up; gate1 candidate had no actual limiter pressure, but no direct A0 credit0 vs C-only, no DOWN, Game, real handset, or beyond this one same-runner reversal in this round. Existing H3285 recovery retained; absence of stall in 60s does not prove all future RAW stalls cured. Do not claim absolute CPU reduction. No repeats, no further source commits from this fixture analysis.
