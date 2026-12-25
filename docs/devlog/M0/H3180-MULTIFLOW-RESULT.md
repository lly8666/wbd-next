# H3180: intake prefix, all Middle processing, per-flow fairness

Native source 6eb95a82ae403fe8e3ff739ea0e601ba8f3a1a8a; build 51749690848. Eight independently allocated Actions (four down, four up). 64/64 eight-flow real TCP exact hashes/EOF, 512 TCP pairs; UDP offer qualified and receiver socket drops zero in all 64. No product promotion.

Down GE20: every one of 32 legs reached existing 1016 shared queue peak, original 1024 total/reserve unchanged. Prefix only unrestricted median TCP +0.68%, UDP loss +0.61 pp, CPU/GiB -0.07%. All Middle +0.52%, +0.34pp, -2.24% CPU/GiB (4/4 improve consumption), all-stream activity +2.5 s median; only ACK workload took helper in these downstream cases. Per-flow fairness +0.31%, -2.76pp UDP (3/4 improve), CPU/GiB +0.25%, but at aggregate 160M UDP loss increased in 4/4 (+0.79pp median) and local UDP refusals increased in all. Not no-side-effect.

Up: all 32 legs had zero local admission refusals/evictions; helper actual non-ACK input activated in most (one all-Middle GE20 N2 had zero, explicitly retained), but healthy GE0 client TX thread 97.8–99.0% duty and GE20 ~91–93% while server TX 45–71%. Results cannot qualify server upload throughput. No hidden per-flow queue capacity expansion. All source flags off.

Archive artifact digests and complete compact per-leg CPU/queue/worker/traffic data under docs/evidence/M0/H3180-MULTIFLOW-RESULT.json. Driver and sealing are materially larger costs (H3178).
