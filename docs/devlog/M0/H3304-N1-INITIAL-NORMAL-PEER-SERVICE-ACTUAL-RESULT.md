# H3304 N1 initial Normal authenticated peer-service actual

UTC 2026-12-27. [Action52115708877](https://github.com/lly8666/wbd-next/actions/runs/52115708877), fixturec22f251998dd942c64134ebc962db15bdac0fcb1; exact corrected product c477e4c168dad5e7c5f11e8415dda885a080cffd, Win52114801464 and Linux52114801350 native SUCCESS. Uses corrected interval between actual positively copied snapshots, cumulative refusal delta and gap/rebase protection; not original 8e489fd source. Two authorized same-runner pairs, Normal Fixed6 IPv6 0→1 SUCCESS, IPv4 1→0 FAILED before actual bulk during A1 original UDP startup duplex, A0 never launched. Actual valid business scope **one IPv6 matched pair** with two same-direction UP unlimited TCP streams each, 4/4 exact bytes/hash/EOF; both original W2Q WinXDP/Wintun Go/Rust+Linux WSL peer sessions, short setup/owned Stop, real GE20 RTT400ms 60s, no application or wire rate cap, physical same ring2048 generic. Actual local adaptive0 quality0 H3299=0 both. No R2 budget, no new physical ring32. No new tests or reruns. No physical-core or hardware throughput claim.

|Artifact|Order / outcome|ZIP digest|
|---|---|---|
|[17978831558](https://github.com/lly8666/wbd-next/actions/runs/52115708877/artifacts/17978831558)|1,0 initial IPv4 A1 startup failure; A0 NOT_RUN|sha256:34fc2c07f7f8e92a39b5141d44ec48f00dcab2e5ac0d7b9a3c31edbc491eaa93|
|[17978527461](https://github.com/lly8666/wbd-next/actions/runs/52115708877/artifacts/17978527461)|0,1 measured IPv6|sha256:59048ca0b0d6f908603fb9f3d727b23c43f03e1fe2e5f63c0c9e4634e85a2073|

## IPv6 negotiated capability and actual report cadence

A0 WBD_H3304_PEER_SERVICE explicit0, both original owners have no N1 link receipt/controller; live /proc Linux server process readback keys: H3304=0,H3299=0,H3303_DIAG=1,H3303 adaptive0/quality0. A1 Linux actual same readback H3304=1. Windows actual `peer_service_receipt` and controller start/stop exist. Both authenticated link owners active=true, active_ever=true, generation1, pending=false. Controller scope generation1 same client; not compared to different protocol/local TCP generation4294989646. Client only consumes server direction reports, server only sends them in this scope. No manufactured report on A0.

|Peer metric|Client A1|Server A1|
|---|---|---|
|hello_prepared|1|1|
|hello_copied|1|1|
|echo_prepared|0|1|
|echo_copied|0|1|
|confirm_prepared|4|4|
|confirm_copied|4|4|
|neg_not_copied|0|0|
|neg_received|5|5|
|independent_neg_prepared|2|3|
|reports_prepared|0|322|
|reports_copied|0|322|
|reports_not_copied|0|0|
|reports_accepted|249|0|
|last_seq|321|0|
|ignored|0|0|
|malformed|0|0|
|stale_samples|0|0|
|invalid_samples|0|0|
|interval_rebases|0|0|
|negotiation_to_active_ms|1|259|
|active_to_first_report_copy_ms|0|6376|
|active_to_first_report_rx_ms|6376|0|
|busy_report_gaps|0|290|
|busy_report_min_gap_ms|0|200|
|busy_report_max_gap_ms|0|300|
|busy_report_over250ms|0|3|
|pending|false|false|

Negotiation_to_active is relative to actual first prepared negotiation message, not authentication/start of formal window; 1ms client and259ms server. First report relative to activation 6376ms actual server positive copy and client receive (different local clocks, not subtract 0ms cross-host transit). Continuous busy copies gap200–300ms, only3/290>250ms, exact no interval_rebases, no malformed/invalid link samples. Max 5/s nominal; 322 delivered positive copied reports over generation and 249 unique received (77.33%); total includes setup/drain. Controller accepts247, invalid2, sequence gaps54, wrong_scope/stale/duplicate0. Gap counter is events, not exact missing datagrams. Controller pressure_reports20 healthy149 work192 (overlapping categories). Link delivery and interval fix genuinely exercised, but rate controller **NOT_EXERCISED**: triggers0 reductions0 recoveries0 improved0 min_cap0 peer_selected0 peer_accepted_payload0; shared relay peer_grants/gated/switches/min/endcap all0. Thus no claim actual cap reduced pressure. Aggregate counters do not supply chronology to infer whether short pressure failed sustained threshold.

|Controller A1 field|Actual|
|---|---|
|accepted|247|
|wrong_scope|0|
|stale_or_duplicate|0|
|invalid|2|
|gaps|54|
|rebases|0|
|pressure_reports|20|
|healthy_reports|149|
|work_reports|192|
|triggers|0|
|reductions|0|
|recoveries|0|
|improved|0|
|no_response|0|
|unused_releases|0|
|stale_releases|0|
|releases|0|
|min_cap|0|
|last_peer_rate|0|
|last_local_rate|0|
|last_pressure_score|0|
|last_initial_rate|0|
|peer_selected|0|
|peer_accepted_payload|0|

## IPv6 business outcome, terminal retry and CPU

A0→A1. Terminal inner client Middle TCP dst45923/45924; first=bytes_sent−bytes_retrans, primary generated ratio; positive actual data copied equals generated, data_noncopy0. Both local adaptive/quality off; N1 actual no peer grant. Resource windows ~70s separate from formal60s. 

|Metric|A0|A1|
|---|---|---|
|Formal TCP Mbps|287.94|290.96|
|Per-flow Mbps|146.42/141.52|140.74/150.22|
|First bytes|2294677504|2263154688|
|Retry bytes|275560216|333888877|
|Logical retry %|12.0087|14.7533|
|RTO/DSACK|2/533|3/520|
|Max silence seconds|1.594|1.412|
|Win absolute CPU s|42.375|43.15625|
|Win CPU/GiB|21.00|21.17|
|Linux absolute CPU s|65.23|66.00999999999999|
|Linux CPU/GiB|32.33|32.38|
|Win whole host busy %|73.88|73.10|
|Linux guest busy %|49.34|49.39|
|Small UDP missed/accepted|371/6000|396/5995|
|Bulk UDP missed/accepted|457/6000|523/5997|
|Voice100 missing/echo/accepted|382/397/6000|401/418/5998|
|Voice100 P99 RTT ms|600.56|649.78|
|WSL direct pressure P99 ms|22.81|18.95|

TCP 1.05%; Win absolute process CPU 1.84% and unit CPU 0.79%, Linux absolute 1.20% and unit 0.15%. Small actual link observation overhead, not proof of no cost (one pair). Retry/voice moderately worse, RTO2→3. These measured variations cannot be attributed to a cap that never actually applied; do not claim feasible quality target met.

## IPv6 independently observed stages

Exact lifetime publication and eth0 vs separate formal netem gate; preserve alignment, not subtract lifetime from formal. GE actual ~20%. Formal eth0 input equals netem in within3 records. Post-GE loss veth/softnet independent same boundary not summed. FEC candidate=Middle offered+direct TUN both. H3271 true early all full and no hard remainder. All Win positive published complete, driver credit waits zero and no invalid descriptor; WorkCredit terminal pending0.

|Stage|A0|A1|
|---|---|---|
|Win publication/eth0/gap %|4511863/4347518/164345 (3.643%)|4559373/4346161/213212 (4.676%)|
|Formal eth0/netem input|4347076/4347076|4345693/4345690|
|Formal netem output/drop|3473460/873616|3476617/869073|
|Formal wan0/post gap %|3208816/264644 (7.619%)|3184007/292610 (8.417%)|
|WSL veth / softnet drops|264649/0+0+0+264649|292617/0+0+0+292617|
|AF_PACKET drops|1526|5222|
|FEC source copied/candidate/gap %|1995888/1794573/10.086%|2016348/1781697/11.637%|
|Repair planned/driver copied|2498680/2498680|2524131/2524100|
|Middle offered/full + direct TUN|1773423/11109+21150|1760662/22650+21035|

## IPv4 A1 actual original startup failure: scope and facts

Artifact17978831558; first A1 launched and authenticated original W2Q owner then actual startup UDP duplex returned win8/linux0 (`public_ready_seen=true`) at41s, before fixture formal bulk/load gate, so no 60s TCP, no load-stage CPU or comparable A0; A0 NOT_RUN, no perfect A/B. Result INCOMPLETE rc1. No formal netem/guest pressure measurement; not parser/env readback failure (lifecycle actual link objects on both ends). Treat as real startup failure on enabled path, product causality not isolated. Both native owners stop rc0 with real Win XDP TX1358 all complete, RX762 drop0 truncated0, server L4 published/completed941, full0 pending0. These aggregate scopes differ from each other, difference179 not exact matched reverse loss. Up exact lifetime filters only; no reverse per-PN or per-control match. No raw per-app log in curated failure artifact apart from original error, no specific route failure logged.

* Client N1 HELLO prepared7/copied7, echo0/confirm0, neg_received0, active=false/ever=false, no reports/control cap, pending=false. Server hello prepared1/copied0, echo prepared8/copied8, confirms0, neg_received7, independent_neg_prepared5, active=false/ever=false, no reports, pending=false, interval_rebases0 both. Server actual H3285 health RX times ns292161527,854796488,1206265641,1552477649,2122289801,17471522362,31700248646; ordinary TX positive copy ns1080492584,1551036937,1910345294,16725173752,31771111084; ordinary HEALTH_TX_STOP accepted5 failed1 blocked0. Client H3285 TX priority attempts7 all accepted, authenticated ordinary reverse Health RX only two mono_ms16506 and31552. Raw aggregate client rejected_or_invalid17 near startup rises28 by ~23s and plateaus, first-delivered42→56 then ~1/sec→87. Cannot assign 28 invalid to N1 reverse ECHO specifically without PN/type wire trace. Server raw kernel1347 drops0 tuple1226 source407/accepted407, parity812/accepted812, candidate/direct TUN407 incl403 UDP, no rejection/open_invalid or Middle offer. Actual FEC server positive source117 repair218; no evidence CPU/queue overload. Thus forward authenticated HELLO reaches server, server reports real copied ECHOs, client N1 doesn't accept them. One observed IPv4 fault, IPv6 actual reverse negotiation/report succeeds; no universal parser failure inferred. Shared raw findings forwarded to architecture/counters/receiver owners for exact-source inspection.

## Decision

Do not default N1 or call user target achieved. IPv6 negotiated authenticated service works and actual reports show corrected ~200ms cadence and copy/receive path, but control not exercised in this pair; peer pressure20 without a trigger, logical retry12.01→14.75%. Historical down-only Normal 0.175–0.280%, far away. IPv4 enabled startup fails before business and no control cap, reason remains unproven pending source/route investigation. N1 first actual outcome is one valid link/one failed startup, not performance fix. No unapproved repeat or mode expansion; separate old-peer compatibility not run. Further work only on specific identified failure/pressure qualification after parent decision.
