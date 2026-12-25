# H3155 A1 rollback and Middle pacing comparison

User requested controlled trials reverting H3154 A2 ingress overlap to exact A1 and separately testing Middle BBR1 700 Mbps initial seed / 600 Mbps default pace ceiling against the original 600/500 pair. A1 product source for original rates is frozen 3c2e2ad875c7d6b55084a59bba74075940fc98d0, build 51705219740. This commit restores the exact A1 v4_embedded_go.rs blob and changes the two default rate values for a temporary frozen high-rate bundle. BBR3 initial value and explicit existing pace selectors remain unchanged. No protocol/handshake/auth/FEC/default-mode change. Revert temporary rate values after build before any default selection. Same two native GE20 dual TCP + 2 Mbps UDP scenarios, three independent paired attempts per architecture; original and high-rate A1 in the same runner. Metrics: TCP bytes/hash, throughput, UDP loss, service-queue pressure, CPU/GiB and owned Stop. Do not compare raw absolute throughput across runners or claim live/physical qualification. Pending build and actual measurements.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Revert H3154 A2 product experiment for A1 control and freeze a separate temporary 700/600 Middle pacing trial."}
```
