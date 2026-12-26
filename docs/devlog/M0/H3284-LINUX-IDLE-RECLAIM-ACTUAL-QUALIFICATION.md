# H3284 Linux idle memory reclaim: exact same-host paired qualification and active-other-lease proof

Candidate product **`5df8f4743b7e2fdcb7dcea145cb7db7d019d3632`**, immutable [native build51933601711](https://github.com/lly8666/wbd-next/actions/runs/51933601711) x64 artifact17906965522 / ARM64 artifact17907006602. Baseline central `01e342643a977b1f77404994044e3cba8abd5f47`, byte-identical native scope `5715585dd3c9738f6aac12fa77f8e6893c3c3043`, immutable build51924040223. Actual [qualification run51934440678](https://github.com/lly8666/wbd-next/actions/runs/51934440678), fixture workflow commit `74b713cad8d1c0f7ecc5a86cb086e42e0b7587be`, single fixture `edc79cf0c79dd3354fd23227a885fc36d103f4fa`, multi fixture `e409d1f08604fad4093186b287bdf445969cf65e`. Independent fixture/evidence branch, no production promotion/deployment.

## Results

**All actual non-ping qualification gates PASS** in twelve paired arms (six same-host pairs, alternating order) and one multi-client case. 288/288 main TCP flows exact hash+EOF, 192/192 post-idle+new-client short request/response exact, 96/96 rejoin TCP streams exact, all two-direction UDP offered windows and source/receiver receipts; native M4 actual copied, every main 120-second connected idle held and sampled, exact process PID, remote lease retirement and original owned Stop/namespace cleanup. Multi-client 16/16 TCP exact + continuous active sibling witness. No forced trim, LD_PRELOAD, malloc environment/GC behavior modification (Go gctrace observation only); actual process env readback confirms only GODEBUG=gctrace=1 amongst diagnostic knobs.

**Original matrix CI 7/7 red, solely a fixture gateway-ping issue**. The fixture scoped only external origin /32 to client TUN, omitted explicit 10.66.0.1/32 route used in prior fixtures. Each of twelve arms has six original ping logs with `ping: connect: Network is unreachable`, and multi's final B ping same: **no ping packet transmitted**, not a measured product ping failure or successful gateway test. Raw original seven red jobs retained. Independently recalculated every other receipt gate (samples, exact flows/UDP offers, actual M4, short, rejoin, FEC idle, memory gate, same PID/remote route, Stops and cleanup) true. No long matrix repeated for this isolated fixture omission. Real quality evidence uses timestamped same-host UDP one-way P99, TCP/EOF and actual short requests before Stop and on re-authentication, not gateway ping.

Weak Fixed6 (400ms RTT /GE20), most important:
- x64 at 120s connected idle: client RSS166.33→72.45MiB (−56.4%), server193.62→101.55MiB (−47.6%), real remote retirement final147.55→35.46MiB (−76.0%). Candidate server independent connected-idle release92.22MiB then last-retire42.40MiB; client three connected-idle releases45.92/188.56/176.06MiB.
- ARM64: client245.94→67.72MiB (−72.5%), server188.91→99.19MiB (−47.5%), remote136.73→52.24MiB (−61.8%). Server releases42.47MiB connected-idle then42.11MiB last-retire; client93.34/121.41/161.37MiB. Actual remote final is not identical to cold baseline; this is substantial demonstrated reclamation, not a general proof zero memory leakage.
- Ten weak actual process calls measured independent RSS/PSS/Anon drops42.1–188.6MiB, duration2.532–19.878ms, original idle/retire scope, busy_owners=0. Clean Normal/Game physically smaller returns,0.64–7.57MiB, actual call126–903us. ARM Normal server call0.64MiB recorded as no significant measured physical drop, not fabricated savings. All actual default enabled policy values and real call source/field checks pass; no event repeated during unchanged idle epoch.

## Paired actual business quality

Three identical 30s source windows per arm, four TCP uplinks/four downlinks + ordinary UDP 192B 1302pps each direction; no rate cap. First two idle45s then final connected120s, post-idle native short transactions, then real 125s remote retirement and same-server new authenticated client. Throughput below is average combined receiver-window application TCP Mbit/s over three equal windows, not drain throughput; CPU seconds/GiB is aggregate server+client CPU divided by that receiver-window work (measured process ticks). UDP loss raw counts/actual offers, median of three per-direction UDP one-way P99s (same host monotonic timestamp, up/down). Short P99 is small-n=8 exact transaction sample, not a stable long-term P99 tail guarantee.

| Paired case | Combined TCP Mbps baseline→candidate | CPU s/GiB baseline→candidate | UDP missing/offered up ; down | UDP P99 ms up/down baseline→candidate | Post-idle short P99 ms | New-association short P99 ms | Raw pair artifact ID |
|---|---|---|---|---|---|---|---|
| aarch64-fixed-weak | 342.32→322.46 (-5.80%) | 57.58→58.11 (0.92%) | 72/117180 ; 91/117180 → 198/117179 ; 113/117180 | 214.204/211.749→214.271/211.800 | 829.667→826.566 | 821.095→827.654 | 17906514572 |
| aarch64-game4-fec-clean | 268.22→268.47 (0.09%) | 99.03→98.92 (-0.11%) | 0/117180 ; 30/117180 → 0/117180 ; 17/117180 | 1.973/1.002→1.980/1.013 | 0.816→0.751 | 1.206→0.809 | 17907522846 |
| aarch64-normal-clean | 1440.98→1476.88 (2.49%) | 15.71→15.41 (-1.91%) | 0/117180 ; 0/117180 → 0/117180 ; 0/117180 | 0.621/0.984→0.622/0.960 | 0.911→2.059 | 0.762→0.673 | 17907417674 |
| x86_64-fixed-weak | 316.84→310.86 (-1.89%) | 58.13→58.63 (0.85%) | 125/117180 ; 143/117180 → 168/117180 ; 144/117180 | 213.985/212.415→214.077/213.468 | 1801.213→1272.147 | 828.086→2216.145 | 17907756638 |
| x86_64-game4-fec-clean | 78.53→78.77 (0.32%) | 305.86→305.62 (-0.08%) | 0/117180 ; 0/117180 → 0/117180 ; 0/117180 | 4.839/1.711→4.842/1.767 | 1.227→1.251 | 1.278→1.199 | 17907567625 |
| x86_64-normal-clean | 622.10→614.36 (-1.24%) | 35.57→35.75 (0.50%) | 0/117180 ; 0/117180 → 0/117180 ; 0/117180 | 0.939/1.753→0.956/1.568 | 1.402→1.417 | 1.146→1.108 | 17907292099 |

Clean pairs throughput within −1.25% to +2.50%, CPU/GiB within −1.92% to +0.50%. Weak x64/ARM throughput modestly lower −1.89%/−5.80%, CPU/GiB +0.85%/+0.92%; no claim of zero effect. Weak UDP P99 nearly unchanged (≈214/212ms), slightly higher low absolute UP loss on both architectures; ARM weak UP missing72→198/actual offers. Short all exact; e.g. x64 weak new-association empirical short P99 828→2216ms, not enough samples to generalize, no hiding variation. Unlike previous H3283 ARM weak first-cycle timeout, all these actual 24/24 main TCP each arm complete under 65s per-socket/115s drain (same 30s source/receive performance window; tail separately recorded).

| Case | Arm | Actual TCP Mbps up/down each cycle | CPU cores server/client each cycle | UDP P99 ms up/down each cycle |
|---|---|---|---|---|
| aarch64-fixed-weak | baseline | 171.9/162.7; 203.0/139.7; 203.5/146.2 | 1.100/1.193; 1.068/1.214; 1.097/1.212 | 213.76/212.43; 214.20/211.06; 214.41/211.75 |
| aarch64-fixed-weak | candidate | 187.9/139.7; 12.7/299.0; 203.2/124.9 | 1.093/1.211; 1.033/0.934; 1.067/1.206 | 214.27/211.80; 210.24/222.38; 214.59/210.38 |
| aarch64-game4-fec-clean | baseline | 140.0/129.1; 137.1/131.3; 135.8/131.2 | 1.477/1.610; 1.479/1.616; 1.479/1.616 | 1.97/0.98; 1.99/1.01; 1.92/1.00 |
| aarch64-game4-fec-clean | candidate | 138.2/134.1; 135.9/130.5; 136.2/130.5 | 1.494/1.615; 1.471/1.607; 1.480/1.608 | 1.57/1.02; 2.04/1.01; 1.98/1.01 |
| aarch64-normal-clean | baseline | 682.2/759.9; 683.8/767.5; 671.7/757.8 | 1.211/1.421; 1.216/1.423; 1.214/1.421 | 0.62/0.91; 0.58/0.98; 0.62/1.11 |
| aarch64-normal-clean | candidate | 699.0/775.4; 717.3/785.3; 683.9/769.7 | 1.216/1.426; 1.235/1.441; 1.208/1.422 | 0.62/0.96; 0.58/0.80; 0.64/1.16 |
| x86_64-fixed-weak | baseline | 189.2/120.6; 53.8/265.3; 191.9/129.7 | 1.003/1.164; 1.068/1.002; 1.020/1.176 | 213.99/211.69; 210.64/217.42; 214.43/212.41 |
| x86_64-fixed-weak | candidate | 15.7/287.9; 190.0/135.4; 175.4/128.2 | 1.013/0.838; 1.050/1.185; 1.078/1.201 | 210.77/221.43; 214.08/211.76; 214.65/213.47 |
| x86_64-game4-fec-clean | baseline | 39.1/39.0; 39.7/40.4; 38.8/38.7 | 1.333/1.460; 1.335/1.456; 1.341/1.463 | 4.91/1.67; 4.76/1.78; 4.84/1.71 |
| x86_64-game4-fec-clean | candidate | 40.0/40.3; 39.1/39.5; 38.6/38.8 | 1.345/1.463; 1.340/1.462; 1.334/1.464 | 4.84/1.86; 4.83/1.77; 4.85/1.68 |
| x86_64-normal-clean | baseline | 275.7/347.7; 269.5/346.1; 279.7/347.5 | 1.213/1.352; 1.229/1.356; 1.221/1.357 | 0.95/1.75; 0.93/1.75; 0.94/1.85 |
| x86_64-normal-clean | candidate | 275.9/347.9; 265.5/347.2; 258.9/347.6 | 1.208/1.349; 1.197/1.347; 1.230/1.339 | 0.96/1.80; 0.97/1.55; 0.91/1.57 |

## Full process RSS/PSS/Anon MiB (last 5 samples median or load peak)

Each cell RSS/PSS/Anonymous independently; peak load+drain each of 3 cycles; idle first two 45s, third120s; remote end real observed retirement within125s. H3283 prior clean-memory study separate.

| Case | Arm | Role | Cold | Connected baseline | Peaks 1 ; 2 ; 3 | Idle end 1 ; 2 ; 3 | Remote end |
|---|---|---|---|---|---|---|---|
| aarch64-fixed-weak | baseline | client | — | 19.89/17.11/8.29 | 363.06/360.19/351.28 ; 314.36/311.39/302.39 ; 313.06/310.08/301.09 | 177.33/174.46/165.55 ; 240.25/237.28/228.28 ; 245.94/242.96/233.96 | — |
| aarch64-fixed-weak | baseline | server | 11.88/10.35/2.04 | 19.24/16.46/7.83 | 327.00/324.18/315.46 ; 263.04/260.22/251.44 ; 282.11/279.30/270.52 | 210.86/208.04/199.26 ; 224.06/221.25/212.46 ; 188.91/186.10/177.32 | 136.73/135.14/125.08 |
| aarch64-fixed-weak | candidate | client | — | 19.93/17.16/8.34 | 294.66/291.80/282.82 ; 239.07/236.21/227.24 ; 314.64/311.67/302.68 | 70.40/67.54/58.56 ; 28.95/26.08/17.11 ; 67.72/64.76/55.76 | — |
| aarch64-fixed-weak | candidate | server | 11.88/10.36/2.05 | 19.48/16.71/8.09 | 258.74/255.93/247.21 ; 302.08/299.28/290.50 ; 292.52/289.71/280.93 | 134.06/131.26/122.54 ; 191.95/189.14/180.36 ; 99.19/96.39/87.61 | 52.24/50.67/40.61 |
| aarch64-game4-fec-clean | baseline | client | — | 45.45/42.68/33.87 | 58.94/56.11/47.23 ; 55.86/53.03/44.15 ; 56.29/53.46/44.58 | 55.21/52.38/43.50 ; 54.90/52.07/43.19 ; 55.74/52.91/44.03 | — |
| aarch64-game4-fec-clean | baseline | server | 12.13/10.60/2.35 | 43.35/40.57/31.68 | 53.22/50.43/41.55 ; 53.56/50.77/41.90 ; 54.18/51.40/42.46 | 49.63/46.85/37.97 ; 49.78/47.00/38.05 ; 50.58/47.80/38.86 | 40.53/38.94/28.69 |
| aarch64-game4-fec-clean | candidate | client | — | 45.04/42.23/33.38 | 58.58/55.70/46.86 ; 61.39/58.51/49.67 ; 56.24/53.26/44.33 | 48.23/45.35/36.50 ; 55.80/52.82/43.95 ; 55.81/52.83/43.90 | — |
| aarch64-game4-fec-clean | candidate | server | 12.23/10.71/2.46 | 43.41/40.61/31.77 | 52.87/50.06/41.22 ; 53.97/51.17/42.20 ; 54.36/51.56/42.53 | 50.11/47.30/38.40 ; 50.60/47.80/38.83 ; 46.87/44.07/35.04 | 36.74/35.17/24.86 |
| aarch64-normal-clean | baseline | client | — | 20.27/17.49/8.68 | 64.38/61.50/52.60 ; 66.70/63.82/54.91 ; 65.65/62.77/53.87 | 55.18/52.30/43.39 ; 56.36/53.48/44.57 ; 59.63/56.76/47.84 | — |
| aarch64-normal-clean | baseline | server | 11.89/10.36/2.05 | 19.27/16.48/7.98 | 50.60/47.78/39.25 ; 57.30/54.48/45.96 ; 55.65/52.83/44.30 | 46.77/43.95/35.42 ; 49.73/46.91/38.38 ; 52.12/49.31/40.77 | 43.08/41.49/31.68 |
| aarch64-normal-clean | candidate | client | — | 20.18/17.39/8.57 | 66.77/63.90/54.98 ; 65.61/62.74/53.83 ; 66.47/63.60/54.69 | 49.43/46.55/37.64 ; 58.88/56.01/47.09 ; 56.37/53.50/44.59 | — |
| aarch64-normal-clean | candidate | server | 11.77/10.26/1.95 | 19.26/16.49/8.05 | 51.26/48.46/39.99 ; 56.79/53.99/45.46 ; 55.73/52.93/44.39 | 47.21/44.41/35.94 ; 49.40/46.60/38.06 ; 50.22/47.42/38.89 | 41.96/40.39/30.58 |
| x86_64-fixed-weak | baseline | client | — | 21.52/17.96/8.51 | 259.09/255.28/245.62 ; 289.49/285.68/276.02 ; 287.70/283.89/274.17 | 194.14/190.34/180.67 ; 175.03/171.22/161.56 ; 166.33/162.53/152.80 | — |
| x86_64-fixed-weak | baseline | server | 13.36/11.17/2.29 | 21.15/17.60/8.26 | 226.26/222.51/212.97 ; 324.72/320.97/311.43 ; 290.26/286.51/276.97 | 113.03/109.28/99.74 ; 171.11/167.36/157.82 ; 193.62/189.88/180.34 | 147.55/145.20/134.15 |
| x86_64-fixed-weak | candidate | client | — | 21.94/18.31/8.73 | 230.40/226.58/216.86 ; 305.15/301.32/291.54 ; 366.87/363.04/353.26 | 69.71/65.89/56.16 ; 72.17/68.35/58.56 ; 72.45/68.63/58.84 | — |
| x86_64-fixed-weak | candidate | server | 13.24/11.07/2.06 | 21.20/17.53/8.06 | 258.25/254.44/244.83 ; 233.51/229.70/220.09 ; 277.07/273.27/263.66 | 120.86/117.05/107.44 ; 114.28/110.47/100.86 ; 101.55/97.74/88.14 | 35.46/33.11/21.93 |
| x86_64-game4-fec-clean | baseline | client | — | 46.87/43.35/33.86 | 52.61/48.79/39.10 ; 53.53/49.72/40.02 ; 53.77/49.96/40.27 | 52.61/48.80/39.10 ; 53.53/49.72/40.02 ; 52.85/49.05/39.34 | — |
| x86_64-game4-fec-clean | baseline | server | 13.49/11.31/2.49 | 45.07/41.54/31.97 | 50.45/46.74/37.04 ; 51.62/47.90/38.14 ; 51.32/47.60/37.84 | 48.84/45.13/35.42 ; 49.41/45.70/35.93 ; 49.93/46.22/36.45 | 39.50/37.16/25.91 |
| x86_64-game4-fec-clean | candidate | client | — | 47.16/43.53/33.86 | 52.66/48.80/38.91 ; 53.18/49.32/39.43 ; 53.39/49.53/39.64 | 49.93/46.08/36.18 ; 52.97/49.12/39.22 ; 52.91/49.06/39.16 | — |
| x86_64-game4-fec-clean | candidate | server | 13.15/11.01/2.07 | 44.92/41.31/31.63 | 50.05/46.31/36.55 ; 51.05/47.31/37.55 ; 50.89/47.15/37.33 | 48.61/44.87/35.10 ; 49.37/45.63/35.87 ; 47.54/43.80/33.98 | 37.11/34.79/23.43 |
| x86_64-normal-clean | baseline | client | — | 21.38/17.84/8.38 | 59.67/55.91/46.27 ; 60.40/56.64/47.00 ; 61.84/58.07/48.43 | 53.50/49.74/40.10 ; 57.65/53.89/44.25 ; 61.52/57.76/48.11 | — |
| x86_64-normal-clean | baseline | server | 13.11/10.95/2.05 | 20.88/17.34/8.06 | 52.09/48.38/38.99 ; 54.75/51.05/41.60 ; 57.76/54.05/44.60 | 48.61/44.91/35.52 ; 53.42/49.72/40.26 ; 51.47/47.77/38.31 | 46.91/44.58/33.64 |
| x86_64-normal-clean | candidate | client | — | 21.84/18.21/8.64 | 61.41/57.58/47.86 ; 65.75/61.92/52.21 ; 64.22/60.39/50.68 | 50.71/46.89/37.17 ; 57.04/53.22/43.50 ; 59.12/55.30/45.57 | — |
| x86_64-normal-clean | candidate | server | 13.25/11.07/2.07 | 21.15/17.48/8.08 | 52.45/48.64/39.16 ; 54.74/50.93/41.46 ; 55.91/52.10/42.63 | 49.00/45.20/35.71 ; 53.80/50.00/40.52 ; 53.85/50.05/40.56 | 44.26/41.92/30.86 |

Actual per-event product log and independent median before/after ±1–6s sampling. Logged anonymous before/after KiB; independent drop RSS/PSS/Anon MiB, elapsed microseconds. Connected owner remains alive; last_retire has active_owners=0. All actual process calls result=1.

| Case | Role | Phase/reason | Active/busy | Logged anon KiB | elapsed us | Independent drop MiB |
|---|---|---|---|---|---|---|
| aarch64-fixed-weak | server | idle-3-start/connected_idle | 1/0 | 133192→89700 | 8404 | 42.47/42.47/42.47 |
| aarch64-fixed-weak | server | remote-retire-observed/last_retire | 0/0 | 84700→41580 | 3254 | 42.11/42.11/42.11 |
| aarch64-fixed-weak | client | idle-1-start/connected_idle | 1/0 | 155552→59964 | 11793 | 93.34/93.34/93.34 |
| aarch64-fixed-weak | client | idle-2-start/connected_idle | 1/0 | 141840→17520 | 11145 | 121.41/121.41/121.41 |
| aarch64-fixed-weak | client | idle-3-start/connected_idle | 1/0 | 222332→57084 | 19878 | 161.37/161.37/161.37 |
| aarch64-game4-fec-clean | server | idle-3-start/connected_idle | 1/0 | 39616→35876 | 667 | 3.65/3.65/3.65 |
| aarch64-game4-fec-clean | client | idle-1-start/connected_idle | 1/0 | 42804→37376 | 714 | 5.30/5.30/5.30 |
| aarch64-normal-clean | server | idle-3-start/connected_idle | 1/0 | 40480→39820 | 126 | 0.64/0.64/0.64 |
| aarch64-normal-clean | client | idle-1-start/connected_idle | 1/0 | 46296→38540 | 696 | 7.57/7.57/7.57 |
| x86_64-fixed-weak | server | idle-3-start/connected_idle | 1/0 | 184684→90248 | 11140 | 92.22/92.22/92.22 |
| x86_64-fixed-weak | server | remote-retire-observed/last_retire | 0/0 | 65876→22460 | 2532 | 42.40/42.40/42.40 |
| x86_64-fixed-weak | client | idle-1-start/connected_idle | 1/0 | 104536→57504 | 7463 | 45.92/45.92/45.92 |
| x86_64-fixed-weak | client | idle-2-start/connected_idle | 1/0 | 253052→59968 | 15068 | 188.56/188.56/188.56 |
| x86_64-fixed-weak | client | idle-3-start/connected_idle | 1/0 | 240528→60244 | 15318 | 176.06/176.06/176.06 |
| x86_64-game4-fec-clean | server | idle-3-start/connected_idle | 1/0 | 36256→34788 | 433 | 1.43/1.43/1.43 |
| x86_64-game4-fec-clean | client | idle-1-start/connected_idle | 1/0 | 39844→37044 | 526 | 2.73/2.73/2.73 |
| x86_64-normal-clean | server | idle-3-start/connected_idle | 1/0 | 43656→41528 | 256 | 2.07/2.07/2.07 |
| x86_64-normal-clean | client | idle-1-start/connected_idle | 1/0 | 45360→38052 | 903 | 7.13/7.13/7.13 |

Normal Fixed6 and Game4 actual FEC idle retirement per native Stop, fields retired_blocks/reclaimed_bytes/remaining_active/remaining_bytes (server main then rejoin). All recorded remaining fields zero. Off no FEC expected.

| Case | Server main;new | Client main | Client new |
|---|---|---|---|
| aarch64-fixed-weak | 360/1995421/0/0; 113/772690/0/0 | 420/4656900/0/0 | 108/138137/0/0 |
| aarch64-game4-fec-clean | 364/1718668/0/0; 131/149280/0/0 | 669/11021220/0/0 | 301/4818518/0/0 |
| x86_64-fixed-weak | 207/2748814/0/0; 96/370753/0/0 | 147/1243170/0/0 | 139/1778089/0/0 |
| x86_64-game4-fec-clean | 155/119876/0/0; 52/38856/0/0 | 368/5695866/0/0 | 122/1893306/0/0 |

## Actual active sibling prevents process-wide reclaim

x64 candidate only Fixed6 GE20/400ms, raw artifact17906433689. Actual two independently authenticated simultaneous clients A and B on same server process and external LAN endpoints. A 30s high pressure then 75s connected idle→local Stop→true remote /32 removal while B continued270s pressure. B real receiver 5s bins through A idle/actual retirement seconds32–191 all positive for TCP and UDP; all B flows8/8 and A8/8 exact; B throughput176.15 up +127.53 down Mbps, A106.90+64.15. B route exact unchanged during A retirement, B still running. **Server zero RECLAIM events throughout B load, including A idle and A remote retirement.** A's separate process could reclaim itself without touching server/B. B then 120s connected quiet: exactly one server connected_idle active_owners=1 busy_owners=0, anon196992→99460KiB, elapsed10794us, independent RSS/PSS/Anon all−95.242MiB. After final B Stop/actual remote retirement, independent last_retire active_owners=0 busy=0 anon66476→19968KiB elapsed3105us. Same server original PID cold13.39 RSS/11.21PSS/2.21Anon; both connected idle26.19/21.89/12.9; A idle+busy B259.93/255.48/246.4; A already retired+busy B283.50/279.58/269.97; B idle end110.67/106.75/97.13; final retirement33.02/30.68/19.50MiB. Both actual lease routes removed, 3/3 Stops0 and all3 TUN/5 netns cleanup. Record displays red solely B post-idle gateway ping never sent (no route), not a reclamation/active-sibling failure.

All paired raw ZIP SHA256 digest/CRC independently verified and every non-ping gate rechecked from receipt. No additional network reruns, no hidden fixture red. Full samples per arm, original timestamped native logs, per-flow raw hashes/tail, GC traces, kernel/cgroup/namespace socket snapshots, exact frozen manifests, and actual process env are retained in artifacts. Linux evidence does not imply Android physical-phone, Windows, or real Internet-device performance.
