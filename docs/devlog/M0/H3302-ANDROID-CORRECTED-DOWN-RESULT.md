# H3302 Android corrected isolated DOWN-only result (2026-12-27 UTC)

Product unchanged: `6e1903b56f54b501f3bf1eff98864f7293191fd0`; actual APK/native build run 52088929230, Linux peer build 52088929164. Corrected fixture [run 52091357259](https://github.com/lly8666/wbd-next/actions/runs/52091357259), both jobs SUCCESS; all 4 directional arms independently qualified VALID. No UP repetitions; retain original bridge report and original artifacts independently. Stock API36 x64 rooted AVD ordinary app UID10150, guest 2vCPU, host 4 logical CPU, uncontrolled one TCP active DOWN for60 s, simultaneous 100pps voice echo, 200pps one-way UDP and ICMP. No rate cap or explicit native CPU affinity. Not physical Android/ARM runtime, not a short connection test.

## Fixture correction proof
Original shared-bridge unfiltered root netem impaired origin-to-server LAN TCP before Middle. The corrected fixture only matches authenticated outer IPv4 TCP on m0droidtap0 (10.248.79.2→10.248.79.3), and m0droids0 (reverse), exact /32 flower classid1:1, skip_hw; root prio default all16 priorities to bypass1:2, netem child10: parent1:1 with unchanged GE20/200ms each direction; pfifo20: parent1:2. Origin 198.19.79.2 route and clients through m0droidbr0 checked preflight and live. Active/final filter same, child backlog/qlen final0, no overlimits. LAN bypass positive with zero drops in all arms; this is now genuine tunnel-only loss. Actual child counters (sent/drop; not parent root aggregate), bypass and origin Linux MIB:
|mode,copy|TAP netem|server veth netem|server veth bypass packets (drops)|origin OutSegs/RetransSegs delta|
|---|---:|---:|---:|---:|
|Normal 0|983432/245806|166984/42403|405493 (0)|387374/107|
|Normal 1|719593/180157|164605/40811|293263 (0)|275189/59|
|Game2 0|1336118/334284|245894/62311|272143 (0)|253991/135|
|Game2 1|1210896/301678|223256/56448|236365 (0)|218329/23|

Old DOWN source origin MIB retrans/OutSegs: Normal189/876,256/1331 and Game184/671,167/698; corrected ratios ≤0.0532%. Old normal DOWN 0.154→0.209 Mbps and Game2 0.119→0.121 Mbps represent origin impairment, not qualified maximum tunnel DOWN. Corrected netem drops/(sent+drops) ≈20%, origin bypass above. Original runs preserved, no product change, no further retry.

## Corrected formal business
|metric|Normal0|Normal1|Game2 0|Game2 1|
|---|---:|---:|---:|---:|
|TCP Mbps|70.1516|48.9169|47.7196|40.1735|
|Formal 60s bytes|526136830|366876458|357897096|301301478|
|Positive bins /60|60|60|60|60|
|Voice miss /6000|173|110|252|202|
|Bulk UDP miss /12000|357|216|548|426|
|Echo success /6000|5556|5841|5696|5756|
|Echo P99 ms|436.652|431.981|427.906|427.650|
|Gateway ping /60|55|59|59|58|
|Gateway P99 ms|439|426|430|423|
|Client native CPU s|25.76|22.99|30.65|27.37|
|Server native CPU s|22.50|18.21|29.00|25.33|
|Client Middle full|0|0|1780|803|
|Client Local TUN full|0|0|45|12|

Normal TCP -30.27%, normalized native CPU/byte client approximately +28%, server+16%. Game2 TCP -15.81%, normalized client+6.07%, server+3.75%. Voice/bulk UDP loss improved under lower offered bulk throughput (not an independent causal QoS improvement); Game ping miss slightly worse. Client Normal RX/TX CPU10.163/15.134→8.120/14.438 s, RAW send stall/reopen1→0; reverse FEC source non-copy2731→18, parity3756→22. Game client lane RX CPU7.282/5.906→6.762/5.329 s; server lane RX2.096/1.717→1.963/1.548. Native AF_PACKET loss0 in all. Guest core avg Normal42.86/60.98→35.22/55.44%, >=95% intervals6→3; Game49.64/71.94→47.81/66.48%, core1 >=95% intervals10→6. Host reaches~100% in both modes; intervals >=95 Normal7→4,Game7→4. Emulator scheduling and real RAW backpressure remain confounders.

## True paired retransmission receipts
|metric|Normal enabled|Game2 enabled|
|---|---:|---:|
|TX marked logical original|15231|15971|
|Retained/scheduled/dispatched/actual receipt|all15231|all15971|
|Actual extra copies/bytes|15231/19266003|15971/19927545|
|Extra vs actual original inner bytes|4.453%|5.723%|
|Delay min/avg/max ms|20.000/20.206/24.564|20.000/20.221/28.048|
|Pending/blocked/cleared/non-copy|0/0/0/0|0/0/0/0|
|Peak queue packets/bytes|272/344080|360/448945|
|RX decoded tags|27218|26248|
|First successful admission|14927|14930|
|Duplicate suppressed|12291|11294|
|Real admission reject|0|24|
|Tracked=expired+live|14927=13148+1779|14930=14383+547|
|Peak tracked /cap32768|3126|2240|
|RX invalid/capfail/recommit|0/0/0|0/0/0|

All pair receipt conservation true, generation scopes correct, reverse TX marked/RX decoded both0; originals and extras distinct actual M4 copies, not enqueue-only. Game2 rejects24 are aggregate evidence, not per-ID proof of a failed first admission then successful second; core unit covers that branch. Normal actual original receipts500708/633388608→342040/432670981, original Retx40614/51375498→15231/19266003. Game original329191/410814319→279027/348212055, original Retx23007/28710321→15971/19927545. Real transmission costs counted and no late pending.
|Bulk logical TCP count/bytes|Normal0→1|Game2 0→1|
|---|---|---|
|Retx count|40615→15232|23009→15969|
|Retx bytes|49263570→18473991|27513957→19093465|
|Retx /first send|8.829→4.662%|7.516→6.072%|
|RTO|4→1|2→1|
|DSACK|6337→264|314→272|
|Recovery episodes|27→33|28→39|
|Undo|1→1|1→3|
|Recovery region waves|299→191|357→286|

Normal FEC source copied518878→375457 vs RX original+recovered candidates485447→357567; gap33431→17890 (6.44→4.77%); source gap covers all source classes and extras, not DATA-only loss. Tag suppression occurs after valid FEC/auth delivery and never counts as actual Middle admission. No inference of lossless outer transport.

## Raw artifact integrity and business EOF

normal artifact ID 17968698599, digest `b698d084b0002de1c6d15435a257f038176b44b9494ea20a78e0c3c3c294ea8b` independently verified, ZIP CRC checked. Official verdict normal-fixed4 down copy1 VALID ; normal-fixed4 down copy0 VALID .
- normal-fixed4-down-copy0/: app and origin identical 557957120 bytes SHA256 `9e50b1a56b59514a2e42aaa9342e29d455af4e657d78c92cd72e83dfbd594213`, EOF true, errors null both, client/server STOP generation 1/1 flows_and_sockets_dropped=1, fixture qualified native teardown.
- normal-fixed4-down-copy1/: app and origin identical 396279808 bytes SHA256 `6a3463b9450d1b633a2243b078a7cea4f25525121751a689cee360d99775766d`, EOF true, errors null both, client/server STOP generation 1/1 flows_and_sockets_dropped=1, fixture qualified native teardown.

game artifact ID 17968714114, digest `14a5a2ec897dc5d331212ce29f4ee320ae885fbf2dc8dc35cccfc3f0bd15a929` independently verified, ZIP CRC checked. Official verdict game2-fixed4 down copy0 VALID ; game2-fixed4 down copy1 VALID .
- game2-fixed4-down-copy0/: app and origin identical 366051328 bytes SHA256 `cd603cf13ce04331f3dc67364fc74fca0590e9ae1d98271d8427283cade439c9`, EOF true, errors null both, client/server STOP generation 3/3 flows_and_sockets_dropped=1, fixture qualified native teardown.
- game2-fixed4-down-copy1/: app and origin identical 314474496 bytes SHA256 `3914f03bded48d44afcc8ab755ce44e23e2fd5bcacbd5707984db1d8d2507a3a`, EOF true, errors null both, client/server STOP generation 3/3 flows_and_sockets_dropped=1, fixture qualified native teardown.

## Decision
Retained original UP: Normal8.433→13.670 Mbps (+62.1%, real RAW stalls/FEC non-copy confound), Game2 31.621→31.149 (−1.49%). Corrected DOWN: both lose substantial TCP speed (Normal −30.27%, Game2 −15.81%) with fewer logical retrans/RTO and much fewer duplicate Middle admissions from paired copies. Marker/dedup mechanics verified; no global default-enable justification; keep H3299/H3302 sender feature optional. This does not reject receiver compatibility/dedup in non-marked ordinary mode. No further repeat requested or initiated.