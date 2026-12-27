# H3305 Android RAW credit actual result (2026-12-27)

## 结论

**两组、四臂均确实完成真实业务和清理，不能默认启用现行 H3305 全入口 RAW credit。** UP 的真实 CPU 未饱和，候选明显减少实际未发送与逻辑重传，正式业务 +45.7%，但在一次真实 RAW 满队列故障期间，入口被塞到 1048/1056，延迟长尾由约 441ms 变成 4421ms，Ping P99 2.658s。原 H3285 每臂仍发生一次真实 FD 轮换。DOWN 的 RAW 压力很轻，实际吞吐却 −30.3%（异方向的同机独立 A/B，不能归罪于持续的 CPU 饱和，也不足以证明具体机制导致全部下降）。质量优先标准下不合格，保持 gate0/default-off；可保留显式实验和既有 H3285 恢复。没有新增或重复运行。

## Provenance and workload

- Actual [run 52127161465](https://github.com/lly8666/wbd-next/actions/runs/52127161465), fixture commit `283ab1b43a31d9cebb8b2f8f3725c3642afcfc1f`, both jobs SUCCESS: 161185273909 UP, 161185273637 DOWN.
- Initial H3305 build-only source was audited before any actual business execution and found the FEC last-seat issue; corrected engine (including `nonpipeline_floor_turns` witness) used for ALL actual arms. No prior-source performance leg or repeat was executed. Corrected product source `a33c80f0b4b58161bdd3e553d240437fe1a91d72`, exact Android x64 signed native build 52126342563, exact Linux x64 native build 52126342577. Workflow's independently passing source SHA, SHA256SUMS, production_release and no test_probe_exports checks. Both raw result archives independently verified product-inputs-current/replayed logs byte-identical, including crates tree 7d9d8efacbf1d76be7e08623b7bd7d23b60071d9, r0 tree 6e6590bbe3ec0f4013d220ad81db550927d1cfd1.
- UP artifact 17983372978 SHA256 `284fb6a333f42938a0a5c16e91977e6f098e2118527d535556b684f7abedea95`; DOWN artifact 17982868592 SHA256 `e5bb75c55ca117b884311fb0ad20bff9667bd61969ca56aa3353e1f1cae3bfa2`. Downloaded bytes independently match Actions digests.
- Each direction is a separate runner/AVD, each A/B in same runner and same exact source/stock rooted API36/x64 AVD, order UP 0→1, DOWN 1→0. One normal-app unlimited TCP connection per 60s formal interval, 192B UDP 100pps echo and 200pps bulk (all arms actual offered 6000/12000), Ping 60. Normal Fixed6, actual profile6 applied on both endpoints, no pending profile and no wire rate limit. Original RAW Android client, L4 Linux server; server actual AF_XDP copy mode (slots256, actual_zerocopy=0, tx_only=1). Explicit `WBD_H3305_RAW_CREDIT=0/1` **only Android changes**; Linux peer always0, H3299=0 and RX_PACKET_STATS=1 both arms. Verified actual running process env on both. All arms genuine generation1 and both owned readers joined/TUN removed; TCP bytes/hash/EOF exact.
- Underlay only, formal RTT400ms GE20 per direction: prio+netem child exact outer TCP IP pair 10.248.79.3→10.248.79.2 and reverse, .200s delay per direction, gemodel, no physical rate shaping. Server/origin LAN bypass unshaped child pfifo. See each arm's `h3246-{direction}/netem-{active,final}.json`, `netem-filter-{active,final}.json`, `receipt.json`. Verified topology and filters, positive netem packets/drops and real bypass, no bypass drops. This models Android host TAP/veth underlay, not a synthetic local raw-socket stall injection. Exact H3285 raw socket readback is direct independent evidence.

### Business rows (A0→A1 even when reverse ordered)

|Metric|UP|DOWN|
|---|---:|---:|
|Formal receiver Mbps|6.24605→9.09815 (+45.66%)|93.49391→65.17717 (−30.29%)|
|Formal receiver bytes|46845391→68236102|701204342→488828771|
|Terminal delivered bytes exact|49905664→72712192|721125376→498417664|
|Bulk-only logical retransmitted/first DATA bytes|3128327/49905665→1075931/72712193|23268980/721125377→12768039/498417665|
|Bulk-only logical ratio|6.26848%→1.47971%|3.22676%→2.56171%|
|Bulk-only RTO count|5→4|1→1|
|Bulk-only DSACK duplicates|198→356|349→343|
|Voice loss count / 6000|357→215|107→82|
|Voice echo returned / 6000|5574→5718|5836→5849|
|Voice echo p50/p95/p99 ms|400.63/420.77/440.57→400.74/2168.34/4420.98|405.20/422.86/430.94→403.22/421.61/431.34|
|Bulk UDP loss / 12000|717→512|217→164|
|Gateway Ping returned / 60|58→55|58→58|
|Gateway Ping p99 ms|433→2658|838→840|
|Android process ticks, ~100Hz|617→755 (+22.37%)|2608→1984 (−23.93%)|
|Android CPU sec/GiB formal, ~100Hz|141.42→118.80 (−15.99%)|39.94→43.58 (+9.12%)|
|Linux process CPU sec (host HZ=100)|2.66→3.30|17.00→11.66|
|Linux CPU sec/GiB formal|60.97→51.93|26.03→25.61|

Ratios above use only actual bulk connection `H3299_MIDDLE_TCP_STOP` dst45940 or src45940, denominator bytes_sent−bytes_retrans; the fixture summary includes the one auxiliary short flow (separate port45912), hence slight difference. Terminal exact bulk SHA256:
- UP0 `1d5e3ce4d1805cd41b93f824c914b33cfcb252df3e7f5a224332ddb98be4f177`; UP1 `b763cb091daa35496ce7df4ddc650bdcc80f5926011a51dc0abd8e04971d0983`.
- DOWN0 `89af5f46ffc0147c8cfbe001720d6029e469b8e289c82c860c43d1fe8f510e44`; DOWN1 `c66b64ba1710438b811c6a514b9154489751583f563cb4289c7311d9ef5b1cac`.

CPU: 35 raw samples/34 intervals, all error-free per arm, ~67.6–68.0s inclusive setup/drain. Android HZ not explicitly queried, report raw ticks as primary and seconds estimated with 100Hz; relative comparison same guest. CPU/GiB denominator formal receiver payload, not offered or terminal bytes. Host per-core avg busy UP0 12.5/14.1/14.7/15.2%, UP1 13.9/17.3/16.9/17.3%; guest avg UP0 11.0/17.7%, UP1 6.5/13.5%. Zero >=95% intervals. DOWN0 host avg 38.0/54.2/50.0/56.0%, DOWN1 32.3/43.5/41.5/45.6%; host saturated intervals across cores 1/1/1/2 both. Guest avg DOWN0 45.9/60.4%, DOWN1 36.2/50.1%, >=95% 1/3→1/1. Individual guest peak/occasional steal may confound; no sustained fully saturated host evidence. 2s granularity does not exclude short individual thread bottlenecks.

## Actual M4/engine/FEC/queue (not inferred from throughput)

|Android client actual lifetime witness, generation1|UP0→UP1|DOWN0→DOWN1|
|---|---:|---:|
|Engine actual turns|29286→32528|71600→49787|
|Engine submitted/copied|142536/127233→179011/176738|270610/270610→182515/182491|
|Engine difference noncopy|15303→2273|0→24|
|Engine backpressure **turns**|535→180|0→3|
|FEC source copied / source not_sent|60049/1950→78256/519|119696/0→80312/9|
|FEC repair copied|67171→98469|150901→102169|
|TCP M4 copied / not_proven_copied|42522/1257→60548/341|58/0→58/0|
|Work credit capacity peak|166/1056→1048/1056|655/1056→512/1056|
|Work refused UDP / UDP evicted|0/0→308/23|0/0→0/0|
|Work pending at Stop|0→0|0→0|
|H3271 early + hard full|0→0|0→0|
|RAW receive packets/drops|57037/0→68052/0|1101572/61→780769/270|
|H3285 stalls/reopened|1/1→1/1|0/0→0/0|

Server actual L4 engine submitted/copied: UP60285/60284→73999/73998; DOWN1423930/1423929→991608/991607. FEC positive source/repair: UP25744/34528→31913/42074, DOWN631967/791951→439716/551880. DOWN actual bulk TCP M4 copied613795→421539, not_proven0→0. Android direct FEC RX proof DOWN systematic_candidate/recovered_candidate479336/133811→338487/90935; compared to corresponding server positive source above, candidate gap18820/631967=2.978%→10294/439716=2.341%. These are generation counters; not physical loss rates. Receiver FEC proof on server unavailable (no extra probe enabled), do not reconstruct UP source recovery from mixed raw aggregate. Linux server raw RX packets/drops UP105309/0→144691/0 and DOWN221194/0→149929/0. Both endpoints all arms H3271 and WBD_M0_TCP_INGRESS full0. Engine backpressure is turn count, not a packet conservation addend. FEC source not_sent and M4 TCP not_proven are different layers, not independent losses to sum. A0 gate0 has only existing M4/source proof and comparable engine cold report, no new per-FD hot counters.

A1 actual RAW grant witness:
- UP engine active102491, limited16308, zero6857, blocked_native_inputs1893, waits6857, min_slots0. P2 nonpipeline_floor_turns=0; explicit gate exercised. Old fd15 reason=stall_reopen attempted129667/copied127631, partial335, zero_eagain179, limited16026, blocked6856, min_grant0, readiness_checks5353, writable_reopens178, grows536, error_probes0, end_limit1 blocked_now1. New fd19 reason=stop attempted49344/copied49107, partial17, zero_eagain1, limited283, blocked2, check2, writable_reopen1, grows32, error_probes0, end_limit32 not blocked. Sum FD179011/176738 exactly matches engine in this arm.
- DOWN engine active164005, limited310 (0.189%), zero84, blocked_native_inputs266, waits84, min_slots0. P2 floor0. Only fd15 final stop attempted182515/copied182491, partial3, zero_eagain3, limited310, blocked84, min_grant0, readiness_checks18, writable_reopen3, grows10,error_probes0,end_limit32 not blocked. No H3285 recovery. This is real short local pressure, not long stall reproduction.
- A0 and all Linux servers explicit0, zero active/limited/zero/blocked/waits, min32, floor0, no H3305_RAW_FD_STOP.

Formal root qdisc egress child packets/drops (different lifetime than M4 above):
- UP client→server m0droids0 104970/26271→144407/36283; server→client m0droidtap0 56681/13679→67696/17243. Actual server LAN bypass 10435→12575 packets, both zero drops.
- DOWN client→server 220905/54930→149652/37917; server→client 1189016/297965→829786/206514. Server LAN bypass 518410→363926 packets, both zero drops. This directly excludes old origin ACK/data qdisc contamination.

## UP late-tail timing: the severe quality failure is concentrated near one real stall

Raw `h3246-up/receipt.json` contains sequence-independent sorted RTT values, 1s receiver arrival bins, actual ping sequence and TCP receipt bins. Exact voice RTT >1s A0 0/5574, max890.782ms; A1 374/5718, >2s303, >4s100, max4980.047ms. No per-echo sequence-to-RTT association was logged, so cannot assign each of the 374 exact chronological times.

|Formal zero-based second|50|51|52|53|54|55|56|
|---|---:|---:|---:|---:|---:|---:|---:|
|UP0 voice received|82|48|0|20|99|97|99|
|UP1 voice received|86|2|4|0|0|392|100|
|UP0 bulk received|172|117|0|38|195|196|198|
|UP1 bulk received|155|3|13|2|0|723|196|
|UP0 TCP received bytes|258369|0|0|1271224|1493203|1493203|1681218|
|UP1 TCP received bytes|328723|0|0|0|0|790876|2466029|

(Note raw TCP bins A0 sec50=258369, sec51=0, sec52=0; A1 sec50=328723, sec51–54 zero.) A1 arrival 392 voice/723 bulk in sec55 from 100/200pps actual continuous offered signals clear prior backlog release; A0 never shows comparable catch-up burst. A1 Ping only >1s seq54=2658ms and seq55=1634ms; seq56=610ms, seq57=400ms. Missing seq3,16,18,52,53. A0 no >1s, missing53/54. Thus late tail is not a throughout-delay trend; concentrated late outage/recovery, with isolated early misses.

Guest client native log A1 `15:08:38 V4_PUBLIC_ANDROID_LIVE tx=127631` equals old FD copied total. Next detection H3285 real fd15 readback outq229056B, sndbuf229376B, poll_writable=false/poll_error=false, 21 samples age2013ms. Immediate FD15 Stop (blocked_now1, end_limit1), real H3285 authenticated re-open fd19 outq0; actual new copy15. Next 15:08:43 LIVE tx176703 (+49072), 15:08:48 tx176736; new FD total49107. New-FD partial17/EAGAIN1 vs old335/179. A0 15:06:44–49 bracket, fd15 outq229696B/sndbuf229376, false POLLOUT,21 samples2049ms; re-open new fd19 and positive6. Archive netem-release coarse ZIP mtime A0 15:05:54 / A1 15:07:42; client Go log 5s coarse wall samples and host/guest no exact wall correlation, so not claim a per-millisecond match. Independent exact arrival bins and native old/new FD positive witness align with a single real late stall and burst recovery. Terminal workcredit peak 1048/1056 and 308 refused/23 evicted UDP A1, versus peak166 and zero refused/evicted A0. H3271 full0 independent. TCP ingress dwell instrumentation had samples=0 for both arms (no hidden probe), so cannot assign exact mailbox dwell or prove every high RTT arose in one queue. Direct evidence does support pressure being moved from failed M4 copies to queue and prolonged interactive delivery around the true stall, rather than CPU saturation.

Reproduction scope: one stock emulated Android A/B per direction, no sustained physical mobile-device validation, no additional tests. Do not extrapolate to all RAW transports or other modes. 
