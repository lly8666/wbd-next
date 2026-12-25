# H3155 A1 rollback and Middle pacing comparison

User requested controlled trials reverting H3154 A2 ingress overlap to exact A1 and separately testing Middle BBR1 700 Mbps initial seed / 600 Mbps default pace ceiling against the original 600/500 pair. A1 product source for original rates is frozen 3c2e2ad875c7d6b55084a59bba74075940fc98d0, build 51705219740. This commit restores the exact A1 v4_embedded_go.rs blob and changes the two default rate values for a temporary frozen high-rate bundle. BBR3 initial value and explicit existing pace selectors remain unchanged. No protocol/handshake/auth/FEC/default-mode change. Revert temporary rate values after build before any default selection. Same two native GE20 dual TCP + 2 Mbps UDP scenarios, three independent paired attempts per architecture; original and high-rate A1 in the same runner. Metrics: TCP bytes/hash, throughput, UDP loss, service-queue pressure, CPU/GiB and owned Stop. Do not compare raw absolute throughput across runners or claim live/physical qualification. Pending build and actual measurements.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Revert H3154 A2 product experiment for A1 control and freeze a separate temporary 700/600 Middle pacing trial."}
```

Temporary high-rate source frozen at `7b91f82a1a0d5d7c160c0100e35823ea09270c62`, build run 51713825569. Restore exact original flow.rs on the working branch while that source builds. Separate paired test reuses the same native harness, two modes (base/A1), both rate bundles, alternating per-run attempt order. Three independent runner attempts per architecture. Retain all outcomes, including admission/UDP regression. No high-rate default on the working branch pending selection.

## Completed scoped Actions qualification

Both exact frozen builds PASS; 6/6 independent Actions and all 24 legs validated, no physical claim. Original bundle and high bundle compared inside the same runner, alternating order, three repeats per ISA. All six artifact ZIP digests and CRC, per-leg results, source summaries and server admission counters independently checked. See `docs/evidence/M0/H3155-A1-RATE-RESULT.json`.

A2 rollback: all 24 legs had zero server TCP/UDP refusals and zero UDP eviction; server mailbox peak122–453/1024, maximum sampled TCP ingress dwell38.971ms (prior A2 four legs peak1016 and max274.632ms). Original-rate A1 UDP missing285/281250 (0.1013%), high-rate A1 379/281250 (0.1348%); all legs 0.0619–0.1856% (prior A2 1.169–7.081%). No receiver socket drops. Original-rate A1 paired TCP changes: ARM +7.57/+3.05/+2.87%, x86 -1.47/-0.03/+2.31%. High vs low paired A1: ARM -6.68/+0.40/+0.13%, x86 +1.26/-0.59/+0.96%; all-six median +0.27% TCP, +1.25% server CPU/GiB. Base rate change median +1.37% TCP. These are small, variable, weak-network-specific effects, not a rate-limit capacity claim. Do not select high defaults. Working branch remains A1 source, original 600/500 rates, H3154 off.
