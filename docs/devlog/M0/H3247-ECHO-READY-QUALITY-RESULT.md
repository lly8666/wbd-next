# H3247 bounded Local echo ready — actual unrestricted-line quality

## Exact source and scope

* Product candidate `fc903bb26b51be1fcc666e1bef366047f9f3de27`, branch `experiment/h3247-bounded-echo-ready`, base 3388ccde295465ca54188e619596d5bc5cbb85b9. Native builds x64/ARM64 exact source, mailbox standalone suite passed, run [51887677892](https://github.com/lly8666/wbd-next/actions/runs/51887677892).
* Opt-in only, both roles in experiments: WBD_H3247_ECHO_READY=1. Existing Local mailbox capacity 1024+32, no new queue/slot/thread; strict IPv4 echo ≤256 bytes, original validation intact. Existing Local service selection; one promotion after 24 Local work units, only pending strict echo, same echo FIFO, unknown/fragment barrier. Same WorkMeta/accounting and no conditional/prefix bypass. H3218/H3239/L1/L3/H3240/split/manual gate excluded. Default remains off in exact source. H3226 sparse UDP remains actual default on client, not server.
* Test path Linux public native client/server, ordinary TUN, no external rate qdisc (100ms RTT delay/GE only, large queue with no overflow), no application rate or manual gate, original inner BBR, 8 real TCP bulk streams + 2 Mbps UDP + gateway ping. Four crossed arms each on same host. CPU/physical placement evidence retained. Windows, Game, physical Android throughput not claimed.

## Actual probe-free confirmation (primary)

[51888586892](https://github.com/lly8666/wbd-next/actions/runs/51888586892), fixture 5b5957d97ad5e2942f89326586fce0f7451dd64b, exact frozen build reused from above. Both jobs pass, 8/8 bulk arms exact bytes/hash/EOF, genuine UDP offer/socket gate, no netem queue overflow, Stop; each arm additionally attempts 80 actual short TCP request-response-EOF transactions, 2s deadline. Native AND wrapper explicitly unset WBD_M0_ACK_PROBE/PORT, no WBD_M0_TCP_INFO or WBD_M0_TCP_PROBE_COST in endpoint logs; parity ACK2 normal default unchanged. Both endpoint echo switch OFF/ON; not yet proof of client-only default. Workflow success is not proof that all short transactions finished within deadline.

| arch/mode/direction | TCP Mbit/s OFF → ON | ping p50/p95/p99 ms OFF → ON | successful pings | UDP loss % OFF → ON | UDP p99 ms OFF → ON | CPU s/GiB OFF → ON | short success /80 OFF → ON |
|---|---:|---|---|---|---|---|---|
| x64 Off GE0 UP |583.91→578.21|117/119/121→101/102/104|40→40|0→0|51.26→51.06|26.46→26.66|80→80|
| x64 Off GE0 DOWN |615.60→636.66|102/107/107→103/106/108|40→40|0→0|57.60→58.50|33.62→30.15|15→34|
| ARM Fixed6 GE20 UP |347.22→330.74|129/143/158→101/118/123|40→40|0.08064→0.17472|68.21→68.63|51.71→53.50|80→80|
| ARM Fixed6 GE20 DOWN |396.97→392.22|104/114/120→103/119/127|40→40|0.12672→0.07488|71.77→72.62|46.79→45.52|19→18|

UP ordinary short TCP success-latency p50/p95/p99:
* x64 219.24/220.96/274.38 → 219.70/222.88/281.84ms.
* ARM 244.04/265.36/1233.35 → 243.03/265.86/1376.96ms (rare tail remains, never claim all normal flow latency fixed).
* DOWN both OFF and ON exhibit severe response deadline failures under saturated bulk; x64 OFF 65 response timeouts, ON 45 response + 1 EOF timeout; ARM OFF 61 vs ON 62 response timeouts. Source origin sent 28→56 and 37→43 responses respectively. This exists already with echo OFF; no causal attribution to echo or proof of elimination. Report separately; successes-only latency excludes censored failures and is not a quality pass. Bulk exact and UDP / ping still valid. Need independent diagnosis of short-flow response scheduling, not a special echo priority expansion.

Actual UP echo client promotion x64=40, max bypass1002, 35,703 examined, scan CPU 0.559ms total; ARM=40, max985, 34,566 examined, 0.182ms total. Both client 52 offered/served, refused0/pending0, peak1, consistent. DOWN client only 25/15 shallow promotions max12. Every ON server 0 promotions and 0 scans, despite actual echo receipt. Thus request-side client Local queue is the observed source of the recovered ping latency; both-role ON test alone does not establish client-only product default. Scan CPU only, not all classification cost.
ARM Fixed6 actual client UP repair planned/copied OFF 1,756,975/1,754,952 -> ON 1,678,380/1,676,921 (99.885→99.913%), both pressure_jobs=0; server 100% both. DOWN server planned/copied 1,995,469/1,993,618 -> 2,001,388/1,998,848 (99.907→99.873%). Grade unchanged; no pressure jobs. Endpoint avg cores (server/client) UP x64 0.536/1.120→0.534/1.119; ARM 0.860/1.092→0.821/1.103. Saturation/physical per-second intervals archived; same-host quality improvement is evidence under load, not cross-host absolute throughput gain.

ARM UP UDP exact offered 52,083, missing42→91 (+49); client/server Elastic refusal and eviction all zero, client served52,084 including background; no receiver socket drops, H3226 map consistent/invariant errors0. Actual observed UP rs0 loss20.04185→19.96175%, reverse rc0 20.09751→20.07293%. Client Local bulk/control refusal1051→1269 (x64 1436→1304); echo refused0. With unchanged Fixed6 and improved planned/copied repair fraction, there is no evidence that the added UDP misses arose at source admission or systemic FEC generating deterioration; per-packet residual loss attribution remains unproven.

## Earlier diagnostic-pressure run (secondary, not default qualification)

Build run also ran four same-host four-arm jobs, 16/16 actual bulk exact, but inherited WBD_M0_ACK_PROBE=2 enables costly nonproduction all-flow diagnostic output. No short transactions in this fixture. This is diagnostic pressure evidence only; no comparison of absolute Mbps across runners/probe regimes:

| UP mode | ping p50/p95/p99 OFF → ON | TCP Mbit/s OFF → ON | UDP loss OFF → ON |
|---|---|---|---|
| ARM Off GE0 |109/110/112→100/101/102|1156.89→1153.76|0→0|
| x64 Off GE0 |115/119/122→101/101/102|649.68→656.44|0→0|
| x64 Fixed6 GE20 |137/156/160→101/115/120|268.46→268.97|0.148→0.117%|
| ARM Fixed6 GE20 |117/134/141→101/112/115|559.91→556.02|0.0269→0.0557%|

All 4 UP ON clients promoted40; max bypass 988/994/999/991; total scan CPU 0.090/0.162/0.562/0.145ms. All server promotions zero. Actual no-probe study above corrects diagnostic confounding.

## Decision

Real unlimited-line UP gateway latency is improved to DOWN class, with small throughput/CPU tradeoff consistent with user quality priority; ordinary UDP and UP short-transaction success preserved. Do not make a global/default claim for this frozen candidate. Next qualification only if integrated product chooses minimum Linux/Android Normal client scope: true unset vs explicit client0, server both unset and no echo receipt, actual native /proc environ proof, same no-probe business, Off/Fixed6/Auto; Android build/functional scope distinguished from phones. H3250 pressure gate not tested or selected. No independent extra native build, no release/package/main change.
