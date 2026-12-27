# H3303 initial four independent Windows Fixed6 uplink forensic arms (not paired)

UTC 2026-12-27. Product `45a70cca7475dbcf1397faeff133d9adfcf42a66` tree `08f53d209d574a6007e7d2790cd7f3e7bd55645e`, same exact no-probe Windows+Linux source. Linux build52098009138 x64 and ARM green; Windows52098009111 attempt1 compiled native DLL/10 named units and 2 Game source tests but strict packaging failed external pinned GitHub raw dependency HTTP503, attempt2 same exact source package artifact17972141336 green. H3299 explicitly0, W2Q default, 60s single direction UP bulk, no application or line rate cap, both sides actual profile6, 400ms GE20 no artificial jitter, same diagnostic instrumentation in both arms; raw [run52099510397](https://github.com/lly8666/wbd-next/actions/runs/52099510397) fixture d511115f5c515f54670b16e0ccbd777b20c8c7a2. All four first actual arms passed original CLI/business/route/owned Stop (original returncode0; 7/7 bulk exact bytes/hash/EOF). All paired workflow jobs failed **post-business fixture KeyError 'enabled'**: newly added Python raw regex had unnecessary double backslashes and parsed an empty dict. All candidate native START/STOP fields were present. Only first arm ran in each job; no second arm, no paired inference. Minimal fixture-only correction 1630cb79c841e864c4453ef5f46d0bc0a791225e validated both Normal and Game regex against actual four STOP lines (8 functional parses, 28 fields each); Game FEC fixture syntax tested independently. No source/package change. New four pair tests authorized by parent, preserve this run red/raw independently.

|leg|artifact / actual first arm|ZIP SHA256|
|---|---|---|
|v6a,2flow,0|17971509282|e5342675ad0ff4545fad52e037b67ef34d4dc856305c9bda6d6cde3674c54e89|
|v4,2flow,0|17972068885|cd5995d616bf4c3ac82947071c97500b4c636ec75f20427b163163f8b6ab3b2a|
|v6b,2flow,1|17972810236|351e14be907281e0097b1ac32e284b1fcdf4c6fe53903213fd30c0377aef6c39|
|single,v6,1|17972216725|3110bebd930f7ac70eaa01aae903d94cac73d5be5580a0487b0e967fc95606b7|

All raw `result/outer-win-starvation/{0,1}/client-native.log`, `server-native.log`, `outer-starvation.json`, `outer-ingress-lifetime.json`, endpoint logs and source-binding evidence available. Explicit0=monitor-only, not true unset, candidate CPU comparison therefore excludes shared observation cost. All results below are four independently observed cases, not treatment comparisons.

## Business and controller witness

|leg|TCP formal Mbps|first bulk logical B|retx logical B|ratio|RTO/DSACK|TCP max silence s|triggers/reductions/recoveries|initial/min cap MB/s|gate accepted/grants/gated|
|---|---:|---:|---:|---:|---|---:|---|---|---|
|v6a0|273.949|2,164,457,472|437,646,856|20.2197%|2/618|1.601|0/0/0|0/0|0/0/0|
|v40|163.110|1,248,854,016|140,422,132|11.2441%|2/269|1.004|0/0/0|0/0|0/0/0|
|v6b1|189.476|1,460,469,760|79,873,433|5.4690%|2/420|1.215|2/1/4|34.877/25.199|811285750/257831/5164|
|single1|168.858|1,297,874,944|58,406,091|4.5001%|1/209|0.927|3/0/9|30.186/18.159|751127494/225438/4418|

Sender terminal `H3299_MIDDLE_TCP_STOP` for exact dst45923/45924 bulk tuples; denominator bytes_sent−bytes_retrans, all TimeWait. Controller copied first is 65,638B larger each case from exact original preflight business; copied retrans bytes match sender logical bulk retry bytes exactly, noncopy0, H3299 extra0. Candidate gate1 exercised true positive grant and actual new payload, triggers/releases actual, both end_cap0, no pressure_events on Windows source, grade strength20; candidate improvements3 each, unresponsive0. Gate0 true disabled all cap/grant counters0. Candidate max retry basis points3708/4416, gate0 7598/21310; interval bp not session percentage. Conservative interpretation: adaptive mechanism actually runs and releases; need same-runner paired results for net quality and cost.

## Exact independent kernel boundaries and receiver conservation

Lifetime exact tuple flower ingress at WSL eth0 and server namespace wan0 from before launch until after owned Stop. Formal qdisc and ingress delta from same impairment context before PRE through tail, not exactly 60s formal TCP business. Do not subtract lifetime from a shorter formal interval. Exact outer configured source41031→443, src/dst/family receipts; eth0 GRO on, l4router0 GRO/GSO/TSO off, wan0 GRO off; counters in raw packet units, no hardware capture claim.

|leg|WinXDP published=completed|eth0 lifetime RX exact tuple|pre gap|formal eth0→netem input diff|netem emitted→wan0 formal gap|veth TX drop=wan0 RX drop|softnet drop (CPU)|AF_PACKET drops|
|---|---:|---:|---:|---:|---:|---:|---|---:|
|v6a0|4,570,291|4,461,130|109,161 (2.388%)|6|402,036 /3,570,494 (11.260%)|402,039|402,039 CPU3|20,181|
|v40|2,440,230|2,440,230|0|3|651 /1,950,205 (.033%)|648|648 CPU0|2,794|
|v6b1|2,775,269|2,763,441|11,828 (.426%)|3|89,949 /2,210,005 (4.070%)|89,950|89,950 CPU3|0|
|single1|2,470,228|2,459,613|10,615 (.430%)|3|70,657 /1,966,766 (3.593%)|70,655|70,656 CPU3 (one reverse)|404|

Every formal input delta equals netem input packets+drops within3–6; actual GE qdisc drops ~19.96–20.07% UP. Post-GE qdisc output minus same-window exact ingress differs from independent veth TX drop by only1–3 packets. The actual `/proc/net/dev` host l4router0.tx_drop and server wan0.rx_drop are same mirrored event, and global `/proc/net/softnet_stat` drop independently agrees. **WSL softnet/veth backlog really discarded extra packets after netem**, separate from configured GE, not an accounting artefact. Do NOT double count veth RX/TX or global softnet in both namespaces; AF_PACKET socket drops are additional and separately match receiver observations. Wan0 lifetime→AF_PACKET observed difference 11+actual socket drops each. Eth0 pre gap is additional loss before exact ingress in v6 cases; WinXDP actual completed equals published, but completion is not end-to-end delivery; precise pre-router cause not established. v6a WSL guest CPU3 softirq56.98% across window and 402k actual drops; other v6 hot CPU3 softirq57.86%/53.53%, v4 CPU0 47.55%. Broad average CPU not 100%; burst softnet drop proof independent of mean CPU.

|leg|actual TX source copied|systematic+recovered FEC candidate|source gap (%)|direct TUN|Middle offered|Middle full|Middle full %|dequeued (pending0)|
|---|---:|---:|---:|---:|---:|---:|---:|---:|
|v6a0|2,021,676|1,753,819|267,857 (13.249%)|20,758|1,733,061|69,531|4.012%|1,663,530|
|v40|1,072,928|1,070,277|2,651 (.247%)|22,342|1,047,935|103,440|9.871%|944,495|
|v6b1|1,222,456|1,170,057|52,399 (4.286%)|21,825|1,148,232|9,760|.850%|1,138,472|
|single1|1,086,229|1,044,388|41,841 (3.852%)|21,981|1,022,407|4,068|.398%|1,018,339|

All four have exact source candidate=direct TUN+Middle offered; Middle offered=dequeued+Middle full, no closed or actual direct TUN write failure, owned WorkCredit final pending0. `H3303_RX_STAGE_STOP pending` is stage outcome cumulative, not resident queue; do not call leak. Source+parity fully copied under Fixed6: planned repair/copied v6a2,531,474/2,531,262 (99.9916%), v4 1,345,103/1,345,103, v6b1,532,612/1,532,579 (99.99785%), single1,362,475/1,362,440 (99.99743%); no active capacity or codec rejects; age, invalid and conflict separately in native log. Source−candidate gap plus Middle refusals is ~16.69/9.89/5.08/4.23% of source copied, analogous to observed retry but not identical DATA-only denominator. Main mechanisms **two independent losses**: post-GE WSL delivery failure especially v6a, and true server Middle queue refusal even when FEC excellent v4. This rules out a claim that FEC arithmetic or current 20ms duplicate causes all high logical retry.

## CPU / UDP quality observations, not causal comparisons

|leg|Win/Linux process cores|Win/Linux CPU s per delivered GiB|Win host/WSL busy %|small/bulk missing of accepted|voice100 loss/echo misses|voice100 RTT p99|direct p99|
|---|---|---|---|---|---|---:|---:|
|v6a0|.639/1.015|23.43/37.23|77.06/52.02|448/5990,637/5990|440/5992,462|638.75ms|22.38ms|
|v40|.361/.714|22.18/43.82|57.41/33.37|76/6000,18/6000|84/6000,113|508.81ms|5.33ms|
|v6b1|.576/.875|30.48/46.28|73.65/48.15|201/5997,231/5997|207/5999,231|581.20ms|148.23ms|
|single1|.527/.811|31.29/48.16|70.90/44.00|162/5998,174/5997|167/5998,194|601.08ms|21.64ms|

All UDP origin socket drops0, no sequence/duplicate problems, all 4 lightweight original short business smoke and owned Stop passed. No simultaneous short transaction benchmark; do not claim loaded short P99. Whole-runner/guest CPU overlap, not additive. Candidate v6b direct RTT p99 148ms unrelated path jitter materially different from other runners; explicit cross-run CPU/quality causality prohibited. Matched rerun needed, no build repeat.

## Middle refusal class and native server TX/RX attribution (after raw audit)

All four `WBD_M0_TCP_INGRESS full` are **H3271 early same-tuple admission refusal**, not hard capacity: raw `H3271_MIDDLE_ADMISSION_STOP early` equals the entire full count in each, invariant_errors0 consistent=true, no remaining true hard-refusal count in these scopes. Current `v4_ingress_fair.rs` near() only triggers when class_count≥capacity/2 and base_count≥dynamic limit−32 (Elastic reserve separately excluded); represented() requires same known TCP tuple already has ≥8 pending Middle records, early path returns existing OfferError::Full and increments refused. The dynamic class limit and 32 UDP seats mean total peak is not equivalent to nominal hard Middle cap. Aggregate logs do not identify individual refused flow IDs or DATA/ACK type.

|leg|WorkCredit total peak/1056|early=full|activations/scanned|peak known /flows|low occupancy admitted|TX owner TID CPU0 pinned|TX CPU s/hot 5s peak|RX stage CPU s/matching other M4 thread TID CPU s/peak|Linux L4 published=completed/full/pending|
|---|---:|---:|---|---|---:|---|---|---|---|
|v6a0|1017|69531|88/86232|991/2|16|1557|33.76/65.19%|34.273 /1556 34.20/64.01%|534937/0/0|
|v40|1011|103440|49/48040|992/2|16|1551|30.57/64.18%|15.734 /1550 15.66/32.81%|437869/0/0|
|v6b1|1000|9760|19/18664|984/2|0|1576|28.71/56.99%|29.989 /1575 29.91/60.15%|412915/0/0|
|single1|1004|4068|8/7856|984/1|0|1563|25.34/55.45%|28.441 /1562 28.35/59.69%|372451/0/0|

TX TIDs are positively bound by actual `WBD_LINUX_SERVER_CPU phase=start/work/stop worker=tx chosen_cpu=0 actual_cpu=0 status=pinned`. Linux RX stage exact thread CPU from H3303 cold Stop independently matches the other similarly named wbd-original-m4 thread sampled in `h3303_guest_threads`; its TID assignment is inferred from matching cumulative CPU not explicit role marker, process sampling includes 5s interval coarseness. A4 helper pinned CPU2 (H3154_PIN); separate wbd-tcp-ready sampled .60/.83/.54/.42s. Process/thread CPU and kernel softirq are separate, no driver/system charge as user-process work.

Especially IPv4, guest hot network softirq CPU0 (47.55% of whole window), also TX owner pinned CPU0. Guest CPU0 5s busy peak91.07%, whole guest busy33.37%; both coarse samples obscure burst queue pressure. True H3271 early refusal at near-threshold exists even with near-perfect FEC recovery and very little WSL extra link loss. Server actual L4 output completed exactly, no ring full/pending; no proven downstream physical output stall. This is actual shared Middle ingress capacity/scheduling pressure, not a proof of hard mailbox full or continuous CPU saturation. Distinguish it from v6 post-GE loss in WSL; v6 softirq loss hotspot CPU3, TX pinned CPU0. No disabled-H3271 rerun justified by this observation (historical H3300 showed shifting early rejects to hard-full may harm short business).
