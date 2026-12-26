# H3286 first candidate actual business qualification (superseded RTO policy)

Source `9a49e75c587122c5d3102375182b3ba7f38ad89f`, native [51955198500](https://github.com/lly8666/wbd-next/actions/runs/51955198500) 3/3, Win package [51955201605](https://github.com/lly8666/wbd-next/actions/runs/51955201605). Actual [51955904002](https://github.com/lly8666/wbd-next/actions/runs/51955904002), fixture commit `888d1083235fe3bec4da4fcda12db91fe5a1a0ec`, 5/6 jobs green, original ARM weak job red preserved. All six artifact ZIP SHA256 digests and CRC independently verified. This source had ordinary RTO fixed at base across all retries; later user changed spec to first 10 fixed then doubling capped 120s. Therefore these actual results are **not final hybrid RTO qualification**. The Game RAW product blobs are byte-identical in new candidate `3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1`.

## Android real stock API36 x64 native RAW, Linux L4 peer, 110s ordinary-UID UP

|Case|TCP Mbps and EOF/hash|Positive sec/max zero|UDP echo|UDP RTT P99 ms|Gateway ping /110; P99 ms|Short exact|Native CPU s/c cores|Actual loaded Health copy/seen (c→s,s→c)|Artifact|
|---|---|---|---|---|---|---|---|---|---|
|Game2 Off|148.77; 2/2|110/110;0|5400/5500|74.54|98;77.0|8/8|0.370/0.820|7/7,7/6|17915586332|
|Game4 Fixed6|47.50; 2/2|110/110;0|5500/5500|61.18|110;85.5|8/8|0.433/0.866|7/7,7/6|17915126718|
|Normal Off|177.76;2/2|109/110;1|5089/5500|10.68|107;8.14|8/8|0.433/0.660|7/7,7/7|17915471592|

Game4 real profile6 both roles, genuine source/parity copies, all 4 authenticated lanes, actual client RAW/server L4. Game2 actual off profile0 and 2 authenticated lanes. All guards default unset, source no-probe, actual Health, owned Stop pass. **Neither Game case encountered a confirmed stalled lane**: every per-lane stop counter attempts=0/reopened=0. Game2 TX raw socket inode18448/17402 maxima221184/209664 bytes; at105.6s 221184/205056 then at111.1s 64512/69120, no stable plateau. Game4 four TX inode maxima146112/161536/140480/138176; four RX queues zero. No actual reopen or post-reopen M4 copy demonstrated. This is functional no-trigger evidence, not recovery mechanism or physical handset certification. Game2 Off offers stronger per-lane pressure, motivating at most one final-source 180s longer run (no seed retries).

Normal Off received real reverse-underlay 2.05s black hole: server namespace OUTPUT drop t28.400–30.450s, 44105 packets; exact integrity and sustained later delivery, no false Health retire.

## Linux 400ms RTT, GE20 weak Normal Off 110s 4UP+4DOWN, independent router reverse pause

|Architecture|TCP up/down Mbps|Receiver positive seconds up/down|max zero up/down|Real reverse DROP count|Ping|Owned stop|Original CI|
|---|---|---|---|---|---|---|---|
|x64|3.794/6.269|110/109|0/1|3828|163/230 P99 879ms|both 0|PASS|
|ARM64|4.718/6.385|110/109|0/1|3736|164/230 P99 929ms|both 0|FAIL|

Both actual pause t30–32, real loaded Health both directions, last20 positive20/20 each direction, continued data after outage. x64 actual 8/8 TCP exact; ARM64 genuine one upload flow sender `sent_fin`, TimeoutError waiting peer completion; receiver EOF, remaining7/8 exact, all24/24 loaded and 8/8 post short transactions complete. ARM UDP up122458/143220 down120271/143220, P99 650.3/663.1ms. The ARМ red was not a setup/parser problem; do not attribute either causally to the later RTO policy. No retransmission interval inferred from blackhole delivery alone.

## Actual Windows WinXDP Fixed6 weak 110s

Exact 9a49 official package / original WSL peer native source equal, 95 ABI closure, 4/4 genuine TCP EOF/hash, 31.16Mbps up, 22/22 short exact by2s, UDP2115/2200 p99 125ms, Ping104/110 p99 120ms, actual reverse block t30.063–32.203s dropped7826, actual bidirectional Health + owned XDP start/stop passed. Artifact17914919263. No claim of 11th retry or final hybrid exact source.

## Immutable artifact SHA256
- h3286-android-game2-off4 `17915586332`: `sha256:0dd2bd042a5553913dba862d8bf076209bbb9b4b7b72f3732a087f5e5f382ca1`
- h3286-android-normal4 `17915471592`: `sha256:1fec378137a179ecb55c8b3aabec53dcbf81fb23796cdf37bbe03e7a78a66021`
- h3286-android-game4-fixed4 `17915126718`: `sha256:7ca5d28c9c6afcfc1f7063151abbb8c00304e6534fd00379b639fa06ff7c2f89`
- h3286-windows-fixed-candidate `17914919263`: `sha256:28be5e5b277f7e9279d729f12982295bfc85edf5c6bbc934bcd0e0f56fff98ac`
- h3286-linux-arm64-normal `17914354190`: `sha256:61cb679ef21f341fc8af76d0684a911f91c8d815db70937b8cba9efd47cd2972`
- h3286-linux-x64-normal `17914354162`: `sha256:ea6d3266a642d54ad8acb40bea02e2a4282b4e5808faa94e9928e86cdf2e3d10`
