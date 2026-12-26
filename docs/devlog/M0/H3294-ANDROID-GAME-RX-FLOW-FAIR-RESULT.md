# H3294 Android ordinary flow-fair Game RX batch 0/1

Product exact 5bce1f1c651214d43ce312753cdd69fa97c50770; all four native builds run52024411994 pass. Fixture frozen 5aec05c52ee60039a745eaf3db6e756f40a6f9b8, [actual run52025184925](https://github.com/lly8666/wbd-next/actions/runs/52025184925), jobs160858439887 Game2 Off and160858440157 Game4 Fixed6 both SUCCESS, artifacts17942133586 and17942885012. Two independent same-AVD DOWN pairs; only actual Android native client WBD_H3289_GAME_RX_BATCH=0/1 changes. Linux server explicitly0, both endpoints WBD_M0_RX_PACKET_STATS=1 and D=0, authenticated high rank ordinary flow-fair small=false both. Actual native no-probe immutable x64 artifacts; actual per-leg active WiFi Network readback, same current real UID10150, wlan0, 10.248.79.3 and handle within each pair (Game2 437197393933, Game4 432902426637); native Root CLI to actual ordinary app UID. All four actual TCP SHA/EOF, FEC mode/lane, owned Stop and 60 positive 1-second receive bins. Original lighter fixture 1 unlimited TCP, 100pps voice + 2000pps same-size 192B bulk, 60s; all 6000/120000 offered, no >10ms late send, same workload; no external bandwidth cap. Not real vendor handset or GUI control, not heavy-saturation study.

## Actual results, 0→1
| Metric | Game2 Off DOWN | Game4 Fixed6 DOWN |
|---|---:|---:|
| Receiver formal TCP Mbps |100.554→102.982 (+2.41%)|26.843→28.147 (+4.86%)|
| TCP post-window delivered bytes |3,967,615→3,221,642|1,724,232→3,442,521|
| Voice primary received /6000 |5845→5856|5999→5998|
| Voice echo returned |5843→5856|5999→5998|
| Voice primary loss % |2.583→2.400|0.0167→0.0333|
| Voice echo RTT p50/p95/p99 ms |6.87/10.12/84.75→6.79/9.71/81.98|9.76/18.94/59.34→10.07/20.12/62.93|
| Bulk primary received /120000 |116837→116989|119992→119971|
| Bulk primary loss % |2.636→2.509|0.0067→0.0242|
| Inner gateway Ping success /60 |59→60|60→60|
| Inner gateway Ping p50/p95/p99 ms |6.61/8.66/17.6→6.88/9.6/79.5|9.96/19.9/59.3→10.6/22.7/149|
| Android client process cores |0.5923→0.5925|0.6163→0.6068|
| Linux server process cores |0.4214→0.4339|0.4304→0.4465|
| Guest cores busy % |67.0/92.1→67.1/91.8|78.2/93.1→78.1/93.1|
| Guest system+IRQ+softIRQ % |37.7/87.2→37.2/87.3|52.0/88.7→51.8/88.5|
| Android RX worker CPU sec sum |17.5405→17.3946|17.4282→16.8277|
| RX worker CPU sec per formal TCP GiB |24.974→24.182 (−3.17%)|92.952→85.590 (−7.92%)|

Actual process CPU averages include surrounding setup/drain; guest USER_HZ100 conventional raw tick normalization, server measured host HZ. RX worker CPU includes actual all packets and timer events; dividing by formal TCP GiB is end-to-end workload-efficiency metric, not pure TCP cost. Voice echo RTT is not one-way latency.

## Actual batch/per-lane and socket receipts

Both modes all active Android lane slots 8, per-lane peak8, truncated=0 and terminal_unprocessed=0. Mode0 batch counters all zero by design (not absence of ordinary RX). All actual RAW per-FD incarnation statistics on both endpoints report **0 drops**. Android FD packet totals Game2 1,534,068→1,568,470, Game4 1,301,527→1,272,680; Linux server 595,640→604,921 and 1,217,606→1,269,567, respectively. Each lane actual STOP present, Linux batch0 unchanged. No FD drop pressure existed. Enabled actual Game2 calls634680 observed1222222 empty343110 data1214423 rejected63 skipped pure ACK7736; average 4.19 observed/nonempty calls. Game4 calls850017 observed672482 empty593571 data669127 rejected139 skipped pure ACK3216; average 2.62 observed/nonempty calls. These are batch-only actual counts, do not subtract them from packet statistics to infer path loss. Individual lane counters and true receiver/peer FEC/Stop are in verdict and raw logs.

## Decision

Ordinary flow-fair supports the same actual Android RX batch, with modest throughput and RX CPU/throughput improvements in both modes under this limited workload. Game2 voice and high PPS loss slightly lower; Game4 baseline practically zero loss and no loss-reduction claim, light loss increase. Ping p99 worsens both modes despite success and near-stable voice echo tail; 60 samples mean the reported p99 is essentially the maximum and a single outlier matters. Do not silently describe this as no QoS regression or fix for socket drops. For a performance-first opt-in, both modes genuinely work. For global/default selection where ordinary-business tail latency matters, one pair per mode and zero kernel FD loss is insufficient for unconditional recommendation; Game4 Fixed6 has larger RX CPU savings, but the tail tradeoff remains. No product changed, no repeats or additional modes scheduled.

## Deadline and queue follow-up from the same raw artifacts

No new trial. Treat missing echoes as deadline misses. Voice >100/150ms actual echo counts Game2 45/9→37/12, missing157→144; combined >100ms or missing 202→181 /6000 and >150ms or missing166→156. Game4 >100/150ms 8/3→15/9, missing1→2; combined 9→17 and 4→11 /6000. Real 100ms deadline miss Game4 0.15→0.283%; small absolute but genuine sampled regression. Ping max Game2 17.6→79.5ms, >100 and >200 count0 both; missing1→0. Game4 max59.3→149ms, >100 count0→1, >200=0; missing0 both. Game2 aggregate voice deadline improves despite one higher ping maximum; Game4 sampled loss/tail slightly worse despite efficiency gains.

Whole Android process CPU seconds per formal TCP GiB: Game2 56.538→55.344 (−2.11%), Game4 220.858→207.011 (−6.27%). RX worker CPU per actual FD packet: Game2 approximately 11.43→11.09µs, Game4 13.39→13.22µs (mixed control/data, not unique payload cost). Actual batch mean including empty calls: Game2 1.926, mean nonempty4.192, empty54.06%; Game4 0.791, mean nonempty2.622, empty69.83%. Sender Linux Elastic refused/evicted=0 all, sender Game2 queue peak70→61/160, Game4 peak76→76/128. Android client Game2 mailbox peak128→123/128, Middle refused283→97 and Elastic2→0; Game4 peak71→107/128, all refusal zero. No source saturation/FD drop evidence in these pairs. Game2 ordinary flow-fair evidence favors enabling as a further measured candidate; Game4 choice should weigh real slight tail tradeoff against stronger CPU efficiency and independent Linux results, not claim perfect quality parity.
