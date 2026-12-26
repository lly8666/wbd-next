# H3287 Linux original built-in QoS actual regression

Product source `3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1` (central e6094dd8 product). Same exact no-probe native x64 artifact run [51956423565](https://github.com/lly8666/wbd-next/actions/runs/51956423565); ARM64 build [51958643201](https://github.com/lly8666/wbd-next/actions/runs/51958643201) success. Actual [51959439103](https://github.com/lly8666/wbd-next/actions/runs/51959439103), fixture commit `9becfa5093dcdcab4b702137fe830910c2083f4d`. First workflow entry 51959208725 failed validation before any jobs (runner context at job level); corrected once. Actual original CI 1/7 green, **six original red preserved**: four scheduler summary guards incorrectly assumed flow-fair never reorders; two L4 rank summary gates assumed exactly two attachment readback lines despite legitimate repeated same-peer, same-generation, same-ranked attach during scoped route refresh. All actual measured arms executed and complete. No real business rerun and no product code changes. Future fixture guard corrections 61c458b2ea49/df5a9cf56192 were committed without dispatch. All seven underlying raw artifact ZIP SHA256 digest and CRC independently verified.

## 1. Client-declared rank: true multi-client server egress competition

Original priority declaration (low/normal/high, native authenticated lease) controls true L4 weighted descriptor grant or participating RAW fq. It is not a static rate limit or minimum service guarantee. Each 24-second real pair: same two independent leases on one original server, equal offered business, high/low then normal/normal then low/high slot swap; 4M TCP+8M bulk UDP each low-load equal and mixed controls. Both endpoints real app sockets, 100pps UDP RTT echo. No product probe. 

### h3287-x64-rank-raw

|Arm|Bulk offer/lease Mbps|Bulk delivered Mbps A/B|TCP formal A/B Mbps; eventual exact|UDP echo A/B out of2400; P99ms|Highest host core average|CPU seconds/GiB|
|---|---:|---:|---|---|---:|---:|
|high/low |80|48.40/5.45|0.75/0.02; 2/2|1414/166; 167.116/1748.889|33.0%|89.05|
|normal/normal |80|27.22/27.21|0.10/0.11; 2/2|830/856; 330.29/351.68|29.2%|91.25|
|low/high |80|5.46/48.20|0.01/0.96; 2/2|163/1428; 1749.551/191.772|31.8%|89.39|
|normal/normal low-load|8|8.00/8.00|4.02/4.02; 2/2|2400/2400; 0.994/1.147|6.0%|70.87|
|high/low low-load|8|8.00/8.00|4.02/4.02; 2/2|2400/2400; 1.025/1.076|7.2%|69.98|

### h3287-arm64-rank-l4

|Arm|Bulk offer/lease Mbps|Bulk delivered Mbps A/B|TCP formal A/B Mbps; eventual exact|UDP echo A/B out of2400; P99ms|Highest host core average|CPU seconds/GiB|
|---|---:|---:|---|---|---:|---:|
|high/low |360|360.00/360.00|20.01/20.01; 2/2|2400/2400; 0.835/0.936|50.3%|12.19|
|normal/normal |360|360.00/360.00|20.01/20.01; 2/2|2400/2400; 0.647/0.699|47.9%|12.12|
|low/high |360|360.00/360.00|20.01/20.01; 2/2|2400/2400; 0.797/0.851|47.0%|11.94|
|normal/normal low-load|8|8.00/8.00|4.02/4.02; 2/2|2400/2400; 0.271/0.272|1.9%|26.06|
|high/low low-load|8|8.00/8.00|4.02/4.02; 2/2|2400/2400; 0.225/0.334|2.0%|26.06|

Actual kernel QoS/ring receipt:

|Arm|Contended-ready turns|Mean grant high/low|Actual accepted high/low/normal|Published=completed; pending|
|---|---:|---:|---|---|
|high/low |168172|12/3|949900/949913/0|1899813; 0|
|normal/normal |0|—/—|0/0/1900245|1900245; 0|
|low/high |22944|12/3|949936/949969/0|1899905; 0|
|normal/normal low-load|0|—/—|0/0/66336|66336; 0|
|high/low low-load|0|—/—|33143/33175/0|66318; 0|

### h3287-x64-rank-l4

|Arm|Bulk offer/lease Mbps|Bulk delivered Mbps A/B|TCP formal A/B Mbps; eventual exact|UDP echo A/B out of2400; P99ms|Highest host core average|CPU seconds/GiB|
|---|---:|---:|---|---|---:|---:|
|high/low |620|530.48/216.38|20.01/20.01; 2/2|2381/2289; 35.656/79.697|87.4%|19.19|
|normal/normal |620|355.95/363.70|20.01/20.01; 2/2|2399/2400; 18.09/12.42|84.9%|20.35|
|low/high |620|235.96/551.40|20.01/20.01; 2/2|2283/2389; 76.882/29.397|86.3%|18.16|
|normal/normal low-load|8|8.00/8.00|4.02/4.02; 2/2|2400/2400; 0.849/0.878|4.5%|42.14|
|high/low low-load|8|8.00/8.00|4.02/4.02; 2/2|2400/2400; 0.85/0.678|3.1%|41.84|

Actual kernel QoS/ring receipt:

|Arm|Contended-ready turns|Mean grant high/low|Actual accepted high/low/normal|Published=completed; pending|
|---|---:|---:|---|---|
|high/low |305378|12/3|1377136/591858/0|1968994; 0|
|normal/normal |0|—/—|0/0/1946219|1946219; 0|
|low/high |323657|12/3|1429428/640817/0|2070245; 0|
|normal/normal low-load|0|—/—|0/0/66664|66664; 0|
|high/low low-load|0|—/—|33276/33204/0|66480; 0|

**Interpretation:** x64 620M offer each under high CPU pressure (core average max87.4%) produced high 530.48/551.40M vs low216.38/235.96M across position swap, equal355.95/363.70M, actual 305,378/323,657 contended-ready decisions, high12/low3 descriptors per qualified grant. All TCP received every second at 20M; aggregate CPU bottleneck limits performance extrapolation, but same-runner actual accepted grant and rank-swap application evidence unambiguously distinguish rank. ARM 360M offer each was fully delivered even mixed, high12/low3 actual grant under 168,172/22,944 brief contended-ready turns, both actual accepted nearly equal because all demand was served; that is correct work-conserving behavior, not a QoS failure and not evidence of rate differentiation under unmet ARM demand.
 
RAW 60M actual TBF+fq historical representative: high48.4/48.2M vs low5.45/5.46M, equal27.22/27.21M. High/low rank moves with client slot. Low TCP actual long delivery gaps16.687/20.414s with21/22 empty seconds; all eventually exact EOF. Equal-rank also lower TCP formal throughput. H3025/H3028 already documented RAW extreme overload starvation; not a newly attributed regression, no guaranteed low rank floor. Low-load two controls on all three backend/architecture groups: all offered business delivered, no destination receiver drops, zero L4 contention/ring full, rank active does not impose static cap. All 30 rank-case TCP transfers eventual exact, real two-generation owned Stop, one physical L4 ring open and drain each arm; the only L4 errors were attachment readback count, where raw logs showed same generation/priority and peer repeated. No extra owner, CQ pending0.

## 2. Packet scheduler: flow-fair vs small-strict

Actual same-runner two policy arms per direction, real native IPv6 outer/L4 and inner IPv4 TCP + 100pps 128B UDP echo + 1200B bulk UDP. Each 24s formal measurement (small packets 156B inc headers, large1228B). Same original CLI authenticated rank high; only scheduler differs. Original native `small=false/true` and matched owner generation, actual ready reorder count and stop. Both policies can reorder: code `v4_ingress_fair.rs::schedule_ready` for flow-fair orders eligible heads by preceding bytes, strict prioritizes <=256B eligible heads while preserving per-flow FIFO. The incorrect added zero-fair counter guard failed only after all true business and stop arms completed; do not interpret it as broken QoS. Offline compare:
 
|Mode|Direction|Offer TCP+bulk Mbps|TCP actual fair→strict Mbps|TX reorder fair→strict|UDP RTT P99 ms fair→strict|CPU s/GiB fair→strict|Highest host core average max|
|---|---|---:|---|---|---|---|---:|
|normal|up|40+120|40.01→40.02|999→190|0.693→0.727|20.51→20.56|14.6%|
|normal|down|40+120|40.01→40.02|472→203|0.802→0.733|21.02→20.87|19.1%|
|fixed|up|20+60|20.01→20.01|634→180|0.637→0.655|25.86→26.03|8.8%|
|fixed|down|20+60|20.01→20.01|253→159|0.591→0.575|26.21→26.03|11.8%|
|game2|up|20+60|20.01→20.01|1914→496|2.061→2.155|69.87→69.43|21.4%|
|game2|down|20+60|20.01→20.01|1616→500|1.644→1.833|67.59→67.55|31.2%|
|game4-fec|up|12+30|12.01→12.01|368→89|1.45→1.352|149.84→145.67|19.3%|
|game4-fec|down|12+30|12.01→12.01|236→117|1.128→1.032|154.53→158.79|38.3%|

All16/16 actual arms original session PASS: exact TCP SHA/EOF, no empty seconds, all 2400/2400 UDP probe replies per arm, all bulk offered/received (Normal300k, Fixed6/Game2 150k, Game4Fixed6 75k), no receiver socket drops, actual matched offered volume, no route/owner failure, native Stop. Maximum per-core average 38.3% so not CPU-bound. Small-strict active TX positive in all eight pairs, preserves throughput and zero loss in tested non-saturated workloads, CPU/GiB changes approximately -2.8% to +2.8%. Latency differences are small and mixed; no universal speedup or overload starvation guarantee. Actual selected Normal Off x64, Normal Fixed6 ARM64, Game2 Off x64, Game4 Fixed6 ARM64 both UP and DOWN. Auto and other mode/architecture combinations not repeated; mixed Game rank competition not tested (Game actual scheduler and rank-applied owner only). No physical NIC/client app beyond hosted real native Linux claimed.

## Artifact IDs and digests
- h3287-x64-rank-raw `17916700800`: `sha256:d20174678a95cd48d7f37c7bde53a3e2926ec88b25b18ea5525c2e94ff18f7b9`
- h3287-arm64-normal-fixed6-scheduler `17916686957`: `sha256:6bdc28a70559a9a51dfe69abfff3df3d7e9e7096d01b256bc4b5a257be3669c1`
- h3287-x64-normal-off-scheduler `17916496919`: `sha256:b23790f33d98c0d5d1b146af86e74a454ad78b7389ec0e27701359f129a27a8e`
- h3287-arm64-rank-l4 `17916473167`: `sha256:b9de5fe772b6f60debeb6c7be63b6cf64e7f4c4111548141d3cd79fdcfc21d53`
- h3287-x64-game2-off-scheduler `17916072734`: `sha256:0c55e1c89ba032118cb3556dce142f0b01d1c1839a228960ce853f1dbaf39206`
- h3287-x64-rank-l4 `17915898339`: `sha256:3c91bbdda752bbfe62e13e9edbe6b7e61dc5844d2277b4a780700d3072f58a03`
- h3287-arm64-game4-fixed6-scheduler `17915803738`: `sha256:9533e5c59c2d6798786ca95b78adab9d316f7555802e897da3dd6ad3507789d5`
