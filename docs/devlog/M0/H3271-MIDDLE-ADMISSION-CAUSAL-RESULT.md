# H3271 — capacity-preserving Middle flow admission: direct causal result

Base H3261 central 9aa2f457b16d26577a04096f7da895eab44a5c2e, candidate product 75dfca9579c276bfabb3cde9d9e10d350fdefac3, exact built source f7821275dd0d73fc8b7e9971c2d9c583000f49b0, branch experiment/h3271-middle-admission. [Action 51897658893](https://github.com/lly8666/wbd-next/actions/runs/51897658893): x64 + ARM64 native both PASS, standalone mailbox 27/27 both, business paired jobs 2/2 PASS, 4 arms each eight actual bulk TCP streams exact SHA/EOF, qualified UDP offered/received sequence and socket, original authentication/Fixed6, shared ingress Stop. No rates in external netem or application. Same-host comparison server gate explicit0 versus1, actual process env verified; existing client default echo untouched and original A4 owner retained. Both arms explicitly enable test-only port16440 aggregate attempt receipt (not an admission policy input); no all-flow diagnostic probe. Both raw ZIPs downloaded and independent nonce/port match checked [ARM17893020188](https://github.com/lly8666/wbd-next/actions/runs/51897658893/artifacts/17893020188), [x6417892022936](https://github.com/lly8666/wbd-next/actions/runs/51897658893/artifacts/17892022936).

Mechanism only original Normal Linux server shared authenticated Middle FIFO. Near original dynamic base limit by 32 seats and Middle at least half base capacity, lazily count structurally valid IPv4 TCP tuples in the live Middle mailbox. Only a known incoming tuple already owning >=8 items may refuse early; unknown and low-occupancy known traffic use original limit. No new slots, no TCP victim, no priority by small packet/port/flags, no service reorder, no new credit, FIFO and prefix retain original finish_pop accounting. Hysteresis clear at half total or quarter Middle. Any accounting error disables additional gate; original queue remains. Witness separately disjoint SYN, FIN-only, FIN+data, data, pure ACK, other counts actual attempts (retransmissions included), bounded 256 tuples, logs only at Stop.

## Actual same-host results

| arch | short completed within 2/5/8s out of 80 OFF → ON | origin responses | bulk Mbps | CPU s/GiB | UDP loss % | gateway ping count; p95/p99 ms |
|---|---|---|---|---|---|---|
| ARM |22/41/50→80/80/80|58→80|344.70→338.24 (−1.87%)|52.98→51.66 (−2.48%)|0.22464→0.08064|40→39/40;120/124→118/123|
| x64 |37/50/60→80/80/80|65→80|319.84→326.30 (+2.02%)|51.77→51.98 (+0.41%)|2.75906→0.16512|40→40/40;119/128→118/126|

Matched ordinary request128/response4096, same initiator and halfclose, 80 scheduled 0.5s apart, 2/5s not cancellation; actual8s. ARM request transfer p50/p95 1635/8446→542/636ms; x64 1434/7404→515/637ms. Origin request FIN wait p95 ARM2192→1.18ms, x641137→1.64ms. Origin response write p95 stays <0.3ms. ARM successful-short (note excludes OFF censored) p50/p95 2298/7415→613/699ms, x64 1482/6317→574/706ms. Every ON short completes within2s. Previous H3270 under same traffic with server pressure had 2s failure mostly before origin request or FIN, now actual causal admission evidence below.

## Direct independently joined per-tuple receipt

All 320 actual app nonce/client source ports match one-to-one the actual authenticated Middle destination16440 tuple (80 per endpoint arm), overflow0. For OFF **all 101 short transactions missing 2s (ARM58+x6443) had SYN/FIN/data ingress refusal; all 50 missing8s (ARM30+x6420) likewise**. Some successes also had refused retransmission attempts. Every ON tuple has zero refusal of any kind, admitted=served=offered. Counts of attempts, not unique on-wire drop counts:

| category | ARM OFF offered/admitted/refused → ON offered/admitted/refused | x64 OFF → ON |
|---|---|---|
| SYN |158/78/80→80/80/0|135/79/56→80/80/0|
| FIN |162/79/83→81/81/0|146/81/65→80/80/0|
| FIN+data |0/0/0→0/0/0|0/0/0→0/0/0|
| DATA |166/76/90→80/80/0|142/79/63→80/80/0|
| ACK-only |494/280/214→526/526/0|532/326/206→521/521/0|
| other |14/6/8→0/0/0|15/3/12→0/0/0|

ON ARM aggregate early refusal290479, low-occupancy admits395, activations15/scanned14733, peak known994/11 flows; x64 early305005/low admits512, activations56/scanned55067, peak996/11. All early only other represented flows, all short early0. Map empty/consistent/invariant_errors0 at Stop. Original queue total peak ARM1056→1026, x641056→1035 (capacity1056). Server UDP refuse/evict ARM44/0→0/0, x641376/26→0/0. Server core0 >=95% intervals ARM36→36, x6436→37; not due to faster runner or unsaturated candidate. FEC server planned/copied ARM1762005/1759620→1740991/1737588, x641628592/1623557→1671434/1667428; original grade pressure_jobs0. No FEC grade change.

Decision: true per-tuple causality and useful same-capacity repair, retain experiment as evidence. Evolution to production candidate must remove witness classification and collection from product hot path and prove genuine default-unset vs explicit0 across Normal Off/Fixed/Auto and UP healthy condition. Do not modify central or assert all-mode default from this experiment.
