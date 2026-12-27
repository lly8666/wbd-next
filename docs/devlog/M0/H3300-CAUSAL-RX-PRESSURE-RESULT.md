# H3300 causal qualification: Normal Fixed6 dual-direction RX bottleneck

2026-12-27 UTC. Exact unchanged Linux product bb6570e425822e0e54f62c5a5fca4ae0ca67bfc9 from original no-probe source [52049093621](https://github.com/lly8666/wbd-next/actions/runs/52049093621); fixture-only commit 46295e08b62d8e6901b77e6fb3b32df0b1f4a437; [52064671045](https://github.com/lly8666/wbd-next/actions/runs/52064671045) 4/4 success, 8/8 formal arms 32/32 independent TCP exact payload SHA/EOF, UDP offered/received, actual ping/short, owned Stop0 both sides and cleanup; no repeated baseline or invalid arms. 120s mixed 2 up+2 down unlimited TCP, direct/low UDP, outer 400ms GE20 no WAN rate cap; Fixed6, flow-fair, both H3299 explicit0 observation (no extra copies). Gate pairs 0 client default→1 client explicit H3271=0, server default both, crossed order x64b. ARM CPU pair both client/server default H3271, fixed server CPU1 and application CPU3, client CPU0→CPU0,2 independent physical cores; CPU2 idle in control, never coallocated to apps. x64 native/app SMT siblings overlap, ARM no SMT overlap. Original executable verified manifest release/no-probe, no product source changes.

## Raw artifact receipts (GitHub API SHA256 metadata; all ZIP contents extracted read-only)
- x64a: artifact 17957953781, SHA256 0c470e8f9e35ed001a1796bdf3add8e5c80494b921ca08ab45db26170c2a2e0f.
- x64b: artifact 17958396180, SHA256 1c9dac155b3d702f7b1fd769470a42d41d5e55d4fb3a0f832d688d7fe66d9f44.
- armgate: artifact 17957813304, SHA256 4cee3a158a405735ed07f60f149da5d8c382e404c1df2f902cb0cf07d47a1d0f.
- armcpu: artifact 17957982717, SHA256 35f30e63f564ba4369b82e5636c94b49e98eb564aa819e1a2d4586171a45d8a1.

## Business and retransmission (logical bytes_retrans / (bytes_sent − bytes_retrans), not extra copies nor outer parity; Conn STOP sums across all flow lifetimes, window throughput excludes tail)

|pair arm|UP Mbps|DOWN Mbps|UP retx % (client)|DOWN retx % (server)|source logical retx count UP/DOWN|timeouts UP/DOWN|short ≤2s/8|short P99 ms|small UDP miss UP/DOWN|large UDP miss UP/DOWN|
|---|---:|---:|---:|---:|---|---|---:|---:|---|---|
|x64a 00-0|167.437|219.879|0.0551|5.0593|1050/127541|0/0|8|853.9|8/7|5/3|
|x64a 01-1|176.101|210.744|0.0352|3.1950|706/77166|0/1|8|892.9|10/6|9/5|
|x64b 00-1|219.563|308.531|0.0823|6.1982|2054/218013|1/8|5|3426.5|8/9|17/7|
|x64b 01-0|236.435|293.928|0.0640|5.6493|1724/190027|0/0|8|823.1|12/12|12/10|
|armgate 00-0|129.031|205.590|0.0590|5.7981|866/136656|1/1|8|846.1|7/10|6/4|
|armgate 01-1|134.253|208.798|0.0484|4.6932|745/112167|2/1|7|1415.8|11/8|2/6|
|armcpu 00-0|128.327|204.445|0.1015|7.2001|1490/169539|2/1|8|914.3|13/7|7/7|
|armcpu 01-1|220.285|154.788|0.0114|0.1680|285/2956|0/0|8|833.0|6/21|5/16|

Each UDP offered 6000 packets, received counts and echo counts recorded separately in raw receipts. All 8 TCP exact short transactions per arm, P99 small sample. No RTT cap or shaping beyond actual GE.

## Native downlink FEC source, candidate boundary, and per-class entrance accounting

|pair arm|server source copied|client systematic+recovered candidate|candidate count shortfall (%)|server DATA/ACK generated|client Middle DATA/ACK input|DATA delta|client Middle early/hard|client Local refused|server Middle early/hard|
|---|---:|---|---|---|---|---:|---|---:|---|
|x64a 00-0|3183689|2547179+635561=3182740|949 (0.0298%)|2648654/505713|2521611/482506|127043|149382/0|27|148/0|
|x64a 01-1|3146389|2517902+627099=3145001|1388 (0.0441%)|2492318/624756|2415743/608952|76575|0/91065|9743|0/0|
|x64b 00-1|4303171|3441402+860537=4301939|1232 (0.0286%)|3735300/538558|3517789/515252|217511|0/239661|16895|615/0|
|x64b 01-0|4195434|3357524+836908=4194432|1002 (0.0239%)|3553718/612412|3364420/584143|189298|216658/0|52|425/0|
|armgate 00-0|2946172|2357297+588058=2945355|817 (0.0277%)|2493549/423300|2357482/402253|136067|156387/0|33|0/0|
|armgate 01-1|3018598|2413799+603993=3017792|806 (0.0267%)|2502263/487009|2390637/468527|111626|0/129383|11491|0/0|
|armcpu 00-0|2933933|2347408+585623=2933031|902 (0.0307%)|2524387/380228|2355348/358423|169039|190031/0|25|97/0|
|armcpu 01-1|2726094|2178390+543452=2721842|4252 (0.1560%)|1762716/934053|1759898/932747|2818|0/0|0|0/0|

FEC count gap is a whole-source accounting delta (includes source types/control, not per-flow packet loss). DATA/ACK counters are actual native Middle wire input/output, no packet-id matching assumption. Client Middle refusal belongs after FEC recovery and before state machine. Raw logs contain source acceptance/repair counts, driver completion, zero-pending credit, reason and per-class admission. H3271 disabled legs correctly have no START/STOP; all other legs exact enabled receipts.

## CPU and wire

|pair arm|client CPU mean cores / s per delivered total GiB|server CPU mean cores / s per GiB|client allowed CPU per-core busy mean %, ≥95%/119|server CPU mean %, ≥95%/119|WAN tx bytes client/server|AF_PACKET drop client/server|
|---|---|---|---|---|---|---|
|x64a 00-0|0.900 / 19.733|0.875 / 19.185|0:91.02% 88/119|2:89.04% 76/119|6697006075/9200808153|0/0|
|x64a 01-1|0.906 / 19.891|0.883 / 19.400|0:91.79% 81/119|2:89.96% 78/119|7016870755/8718315704|6/0|
|x64b 00-1|0.879 / 14.155|0.872 / 14.036|0:89.04% 64/119|1:88.7% 66/119|8699982207/12768165595|0/0|
|x64b 01-0|0.905 / 14.500|0.846 / 13.555|0:91.4% 80/119|1:86.39% 47/119|9348641074/12185808961|0/0|
|armgate 00-0|0.922 / 23.391|0.903 / 22.907|0:93.03% 93/119|1:91.49% 87/119|5225777869/8614924703|169/0|
|armgate 01-1|0.924 / 22.864|0.910 / 22.537|0:93.14% 88/119|1:92.1% 90/119|5442279825/8666101567|0/0|
|armcpu 00-0|0.927 / 23.660|0.889 / 22.695|0:93.52% 90/119|1:90.26% 82/119|5226218609/8718936718|302/0|
|armcpu 01-1|1.152 / 26.087|0.917 / 20.777|0:56.25% 37/119; 2:61.63% 44/119|1:92.33% 100/119|8739492056/6402003950|0/0|

## Conclusion
- Gate disable alone is insufficient: down retrans 5.06→3.19%, 5.65→6.20%, 5.80→4.69%; client early drop moves to hard-full 91k/240k/129k, new Local refusal 9,743/16,895/11,491 versus default 27/52/33, short tails worse in three arms. Do not disable globally.
- Independent ARM additional client CPU core causal witness: Middle rejection 190,031→0, source FEC gap 902→4,252; logical down retry 7.20→0.168%, up .1015→.0114%, timeouts 2/1→0/0, total 332.77→375.07Mbps (+12.7%). Up +71.7%, down −24.3%; server saturated; do not claim added cores automatically increase down throughput. Client unit CPU +10.3%, server −8.5%; small down UDP loss 0.1167→0.3500%, large 0.1167→0.2667%, short P99 914→833; neither physical endpoint default selection nor theoretical generalization. The underlying receive service capacity is causal, no FEC defect needed to explain >5% retry. This evidence motivates both less redundant client CPU work (B1/B2) and actual receive-feedback control (C), measured separately under same one-core stress.

```feature-impact
{"kind":"none","ids":[],"reason":"Record four controlled H3300 causal paired runs, no selected product behavior."}
```
