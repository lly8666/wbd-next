# H3178 actual system stage profile result

Frozen exact source 490c5e0f719b201080b5794a7f9c1a8def8c8294 build 51748518792. Four same-runner Actions 51749064756,51749064943,51749103194,51749103197, 32/32 exact TCP hashes/EOF and actual 2Mbps UDP offered/no application socket drops. 8 TCP GE20 Fixed6 cap160 and uncap, original 600/500, same-source A4 on or H3176 combined, probe on/off reversed order. CPU samples near actual gate; live diagnostic phase aligned by wall/monotonic pair and one-second sample boundaries; raw ZIP hashes/CRC verified. Rotating 1/32 call samples used to estimate stage CPU by observed calls/samples, not exact profiling or mutually exhaustive partitions. FECSource/FecDue nested in seal inclusive, RxOffer nested in RxConsume; do not add. Service includes main CPU and wall waiting/joins, helper actual per-thread measured separately. Approximate phase windows.

Calibration: uncap H3176 probe-on vs off TCP median -1.31%, server CPU/GiB +1.07%, UDP -0.21 points; A4 median TCP -1.19%, +0.65% CPU/GiB, UDP +1.28 points. Capped A4 on/off on two already saturated EPYC7763 had UDP +20.07/+9.67 points (large perturbation/variance), preserve rows; no claim probe has zero overhead. Use this to locate large consistent stage magnitudes, not to select a performance candidate or equate all runners.

## Actual dominant consumption, H3176 uncap steady 6–36s

Median four main TX thread sample-based CPU shares:
- seal inclusive route/FEC/AEAD/PN: 33.66% (individual 27.1–49.7%); FEC source substage16.27%, due substage20.72% are independent nested estimates, not additive.
- M4 driver header/checksum+L4 copy/publish/kernel: 28.30% (24.5–33.4%).
- actual driver completion settle: 10.85%.
- socket/timer owner service: 11.77%; ordinary Middle0.58% and actual shard Middle batch6.08%.
- queue+prefix draw ~1.08%, output staging6.02%, owner refresh0.50%, receipt2.36%, separate repair2.77%. RX receive27.03%, consume inclusive36.08%, nested offer5.71% of independent RX thread, not same denominator as TX. RX total sampled steady ~5–6 CPU seconds vs main TX ~27–28s over roughly30s, under these conditions not main limiting CPU.

H3176 capped startup 0–6s median seal33.3%, driver29.2%, settle9.9%, service10.0%, batch Middle6.3%; uncapped startup seal33.5%, driver27.7%, settle9.6%, service10.2%, batch6.3%. Broad dominant stages remain backend, not merely an overloaded intake mutex. For V3 unrestricted example ~49.7% seal,25% driver; slow EPYC ~27–28% seal and32–33% driver. All actual CPU/UDP/queue data retained, no exact sum of estimates claimed.

Conclusion: further pure intake batching/flow discrimination may improve fairness and activation but cannot alone greatly lift overall output capacity. Prioritize actual seal/FEC mathematics and immutable driver header/checksum/UMEM/kernel stage cost, then safe async overlap with actual receipt token/fence. No larger queue until actual consumption exhausted; larger entry may only postpone continuous overload. H3182 independent checksum/driver microprofile, H3181 true local M4 identity, H3180 fair-prefix scope tested separately. No new default.
