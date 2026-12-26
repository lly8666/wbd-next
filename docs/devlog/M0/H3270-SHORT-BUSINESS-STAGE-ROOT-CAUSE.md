# H3270 — unrestricted downlink bulk load, ordinary short request stage diagnosis

## Scope and integrity

Product source `99e46259ad9d9f4589d9ae6e58e41f6b3b9a14f5`, central doc HEAD 9aa2f457b16d26577a04096f7da895eab44a5c2e. Reused exact H3261 Linux x64/ARM64 native archives from [51891902491](https://github.com/lly8666/wbd-next/actions/runs/51891902491), artifact IDs 17889169752/17890302744 respectively. No product change or recompile. Independent fixture 73b47c65febd94971a88a0e5b2f5959ba85cca15; [H3270 run51896779136](https://github.com/lly8666/wbd-next/actions/runs/51896779136), both jobs success and 6/6 actual test arms; all four bulk arms each 8 streams with exact bytes/hash/EOF, UDP actual offer and socket qualification, Stop. Raw evidence [ARM17891882098](https://github.com/lly8666/wbd-next/actions/runs/51896779136/artifacts/17891882098) and [x6417891744452](https://github.com/lly8666/wbd-next/actions/runs/51896779136/artifacts/17891744452), both downloaded and nonce records independently reclassified.

Same host namespace fixture, external symmetric uncapped netem GE20, 100ms RTT, Fixed6 unchanged. 40s bulk window, no extra ACK all-flow probes. Same actual 80 connections in each arm, one initiation every 0.5s from same client, 128-byte nonce/checksummed request, client write half-close, origin reads exact request and request EOF, then 4096-byte exact response with half-close. 2s and 5s are non-cancelling observation cutoffs, real observation continues up to 8s, max17 client concurrency. Origin accepted work may be late and independently observed until >bulk window. Check CLOCK_MONOTONIC same Linux time namespace identity and 0 monotonic/boottime offsets in both app peers and wrapper, so app-to-app elapsed is legitimate (not hardware wire timestamp). Idle means zero bulk but low-volume DOWN UDP 2Mbps and gateway ping retained, same impairment and short app. x64 idle/up/down; ARM idle/down/up. Limitation: product counters aggregate by class, no per-nonce drop attribution or residence samples (samples=0), and endpoint app timestamps do not identify internal protocol event.

## Actual short and bulk results

| arch / mode | short complete ≤2s / ≤5s / ≤8s (out of 80) | actual origin replies /80 | bulk Mbps | UDP loss % | ping success and p95 ms |
|---|---:|---:|---:|---:|---|
| x64 idle |79 / 80 / 80|80|0|0.3226|38/40;229|
| x64 UP |80 / 80 / 80|80|511.84|0.0845|40/40;116|
| x64 DOWN |30 / 47 / 56|67|574.53|0.1248|40/40;117|
| ARM idle |80 / 80 / 80|80|0|0.3686|39/40;115|
| ARM UP |80 / 80 / 80|80|302.24|0.0749|40/40;109|
| ARM DOWN |23 / 37 / 47|59|368.13|0.2054|40/40;115|

Thus matched short profile is robust with UP bulk and no bulk; the prior DOWN failure is neither a different request-size artifact nor simply cancellation at 2s. DOWN results do not establish browser website failure: this is an intentionally half-closed transaction with quantified deadline; actual general application behavior can differ.

## Raw nonce first missing step at each deadline, both DOWN arms combined

| cutoff | complete | request not yet complete at origin | request complete but origin awaits FIN | origin write unfinished | return first byte missing | return remaining payload | return FIN |
|---|---:|---:|---:|---:|---:|---:|---:|
| 2 s |53|99|7|0|0|1|0|
| 5 s |84|59|8|0|0|8|1|
| 8 s |103|38|6|0|0|13|0|

All 160 client local connect, request write and half-close completed within 2s (this is client proxy acceptance, not remote origin connect). 106 of 107 2s failures (99.1%) had not reached origin response generation; 44 of 57 8s failures likewise remain pre-response. Missing late requests or request FIN dominate, and a second issue exists in completing reply payload after the first response bytes. 27 origin accepts lacked recognizable nonce (no full first four bytes); one connection was not accepted at origin during observation. Ten of the 23 timed-out client transactions whose origin eventually sent actually had origin send after the 8s client cutoff. 15 identified origin requests completed and 16 replies were written after the 40s bulk window (some last scheduled requests naturally overlap tail), with substantial individual late request delays up to 31.56–32.15s. Per-quarter short 2/5/8s success, x64 [5/6/9,10/15/16,6/10/12,9/16/19], ARM [2/5/8,7/9/9,8/11/13,6/12/17]. Not a startup-only problem.

## Actual endpoint stage elapsed (ms)

| arm | request write to origin complete p50/p95 | origin wait request FIN p50/p95 | origin request FIN to reply write p95 | reply write to client first byte p95 | reply write to client complete p95 |
|---|---|---|---:|---:|---:|
| x64 idle |152.77 / 752.35|0.023 / 0.036|0.058|54.87|66.71|
| x64 UP |154.38 / 171.48|1.76 / 17.17|0.136|57.21|71.94|
| x64 DOWN |1774.94 / 7598.32|0.052 / 2420.28|0.114|59.03|368.33|
| ARM idle |154.89 / 284.36|0.034 / 13.09|0.117|54.90|66.37|
| ARM UP |157.12 / 175.27|2.72 / 16.18|0.211|57.84|153.65|
| ARM DOWN |2197.12 / 19561.52|0.038 / 1393.08|0.150|63.53|399.90|

Intervals computed only for both observed endpoints; non-arrivals separately counted above so do not confuse successes-only p95 with overall deadline quality. Actual origin computation/write time is trivial. First reply delivery, where observed, remains around expected physical delay. DOWN late request and FIN delivery before origin application response is the principal target; reply payload remainder is secondary.

## Queue and CPU evidence

| arm | server Middle refused / peak | client Middle refused / Local refused | main server TX percent, >=95% intervals | main client TX percent, >=95% intervals |
|---|---|---|---|---|
| x64 idle |0 / 8|0 / 0|2.0 /0|2.1 /0|
| x64 UP |0 /360|9976 /2024|43.6 /0|96.4 /39|
| x64 DOWN |351545 /1048|14684 /1119|95.4 /35|44.8 /0|
| ARM idle |0 /6|0 /0|4.9 /0|2.8 /0|
| ARM UP |0 /187|4176 /1003|43.5 /0|96.3 /39|
| ARM DOWN |367640 /1054|779 /76|94.2 /35|56.1 /0|

Peak vs original capacity1056; server Local refusal0 all arms. DOWN server physical CPU0 >=95% 36/35 intervals (x64/ARM); UP client principal worker >=95% 39/40 but server no saturation and ordinary short flows80/80. This supports overloaded server Middle ingress capacity and scheduling as a strong leading hypothesis; packet-level proof unavailable. Cannot equate a total Middle refusal count to exact rejected short-flow packets. Aggressive per-flow short admission protection is only a candidate until causal verification. Existing fair consumer scheduling alone cannot rescue a rejected head. Preferred next step: minimal checked per-flow admission receipt for known-flow ordinary control/data plus bounded same-capacity sparse/low-occupancy flow protection if evidence supports, not unconditional small-packet priority or bigger queue. Keep original authentication, ordering, shared credits and all deadlines, no broad instrumentation.

Earlier H3248B four no-probe pairs had DOWN short126/320 within2s vs UP319/320 with different short payload shape and early cancellation; origin replies193/320 vs320/320. Original test was useful symptom but not causal proof. H3270 eliminates those two confounds. No more tests, no changes to central product.
