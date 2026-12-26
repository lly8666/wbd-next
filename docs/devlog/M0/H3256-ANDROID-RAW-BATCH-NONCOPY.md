# H3256 actual Android RAW transmit batch diagnosis

Original product `1769f1f27cd1254264ccee7cb06d5440a265211b`, diagnostic-only Android candidate `3727c58c5edf64ca899fa1f48acfde35967b3094`, only product file `wbd-platform/src/linux_raw_carrier.rs` changed to optional numeric per-batch signal/prefix/preflight observer enabled on test Android guest, aggregated at drained Stop. Native build [51889216754](https://github.com/lly8666/wbd-next/actions/runs/51889216754) PASS. Actual [51889298761](https://github.com/lly8666/wbd-next/actions/runs/51889298761), job160426701928 PASS, raw ZIP17888279226, two fresh Android sessions one emulator (Normal Fixed6 UP, Normal Off UP), exact original Linux native peer `1769f1f2` from H3243. Product tree difference allowed exact diagnostic source file only. No outer bandwidth limit / ACK_PROBE / FEC downgrade / route authority change. Actual ordinary app two TCP flows exact SHA+EOF, 20s receiver window; 50pps/192B UDP echo and actual source-bound ICMP gateway. Owned Stop and actual stock API36 emulator. Not a phone or cellular throughput test.

Counts aggregate repeated scoped raw owners, exact accepted includes actual copies, uncertain index count separate. No unaccepted suffix retransmission by this observer.

| Client mode/signal | actual syscall | calls | submitted | accepted | uncertain | untouched |
|---|---|---:|---:|---:|---:|---:|
| Fixed6 FEC None | yes |11711|280823|280823|0|0|
| Fixed6 FEC Backpressure (EAGAIN11) |yes|4405|99469|0|0|99469|
| Fixed6 FEC PartialErrnoUnavailable |yes|7479|209212|105253|0|103959|
| Off None |yes|17800|375533|375533|0|0|
| Off Backpressure (EAGAIN11) |yes|116|1241|0|0|1241|
| Off PartialErrnoUnavailable |yes|1692|43591|20981|0|22610|
| Off RouteStale |**no (preflight)**|1692|37324|0|0|37324|

Fixed6 kernel batch totals 589504 submitted, 386076 accepted, 203428 untouched, zero uncertainty; actual product source noncopy78140 + parity noncopy125287 =203427 (difference1; source+parity and driver counters not strictly same record classes). Client source accepted261546, source copied183406; parity planned328286/generated328055/copied202659, pressure_jobs0, expired-flight289; client TCP M4 copied182439/not_proven78001. Linux server FEC planned131253/copied131247, TCP noncopy0. Client queue peak243/1056, zero refusals/evictions. First actual kernel invalidating witness: `generation=1 ifindex=16 mtu=1500 fec=true signal=PartialErrnoUnavailable submitted=31 accepted=21 uncertain=None same_scope_reobserve=true`.

Off totals (including preflight) 457689 offered, 396514 accepted, 61175 untouched (vs client TCP M4 nonproof61094, 81 other/control packet difference); kernel-only 420365 submitted. Client queue peak645/1056, zero refuse/evict; Linux server peak180 zero refusal. First actual invalidating report `generation=1 ifindex=16 mtu=1500 fec=false signal=PartialErrnoUnavailable submitted=5 accepted=4 uncertain=None same_scope_reobserve=false`. 1692 actual partials and 1692 next preflight RouteStale observations, old scope stopped/reopened repeatedly; exact root of additional untouched occurs before kernel because old Off scope is permanently invalidated on positive partial unlike original FEC path. No concrete ENOBUFS105 or definitive route/device/MTU/other errno observed. Partial return lacks suffix errno by Linux sendmmsg contract, not a captured ENOBUFS. Narrow Android Off fix candidate may allow later fresh same-scope reobservation, keeping original route/MTU/interface/generation verification and never replaying original sealed suffix or uncertainty. Fixed6 EAGAIN/partial actual backpressure is independent; must assess socket readback and bounded policy, not guess more slots or change FEC grade.

| actual UP mode | TCP formal Mbps | UDP offer/origin rx/client echo | UDP p99 ms | ICMP replies/20 and p50/p95/p99 ms | server/client raw CPU ticks |
|---|---:|---|---:|---|---|
| Fixed6 |108.34|1000/977/977|14.87|19;5.06/13.4/13.4|917/1486 |
| Off |185.21|1000/920/920|14.08|20;5.56/15.9/19.4|871/1397 |

The diagnostic build uses numeric map key counts per *batch*, not per-packet logging. Because actual Off reinstantiates owner on stale path, drained scopes emit individual rows; sums above aggregate those rows. This is mechanism evidence, not overhead-free A/B throughput. No default promotion or release.
