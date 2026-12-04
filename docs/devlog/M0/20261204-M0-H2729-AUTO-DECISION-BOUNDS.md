# H2729 — Auto decision-specific evidence

## H2728 result

Source 756297fbe85e86099e174fe40da55b6641f7da7a; run 47299113239; ARM64 ABBA job 144928474547. See docs/evidence/M0/20261204-H2728-AUTO-PREDECODE-RESULT.json. Original job logs only, no independent artifact ZIP audit. Four exact crossed TCP legs (bytes/hash/EOF and Stop), UDP nested sets, 6 process rc zero per arm. Native Linux x86/ARM jobs succeeded. Windows job failed in m0_windows_native_fec2_original_owner_aead_first_delivery_rs16_and_stop: test used cold fixture with m2 absent.

Predecoder counting eliminates the false ~47% clean loss (valid fast clean missing=0); averaged CPU/GiB 73.22 -> 66.87, outer Mbps 167.45 -> 136.51, UDP residual 0.04293% -> 0.31147%, UDP p99 415.16 -> 452.78ms. TCP remains offered-rate limited around 50 Mbps duplex. Candidate never rises during the actual GE20 phase. No Auto acceptance.

## Decision

Matched first-send evidence is a partition: F first accepted, M definite missing, O definite observed, U uncertain. M/F is a lower bound on loss even when O/F is below 90%; M/O is NOT that lower bound. Example candidate client at ~110s: F581 O415 M131 U166, lower 22.55%, observed-only 31.57%. Another pair at ~130/132s has 136/589 and 140/584 confirmed missing despite slow coverage failure. Existing uniform completeness gate blocks most rising decisions in the very interval that needs protection.

Use existing matched evidence in the existing Linux Go and Windows Rust Auto actors: for incomplete matched windows only, allow an upward candidate based on M/F with actual-k, existing minimum fast observations and two consecutive rising samples. Preserve full-window requirements for downward decisions. No upgrade from unavailable/stale/host-limited evidence, no synthetic positives, no new feedback or controller. Same target, grades, cadence, hysteresis, fixed mode and default. Existing complete-sample policy unchanged. Repair uncertainty remains UNKNOWN/CENSORED. Model still IID; GE/availability and burst effects remain empirical. Do not infer performance benefit before validation.

Also initialize the existing Windows lane owner in the failing test fixture before quality-window use; no production owner or wire change. Include original policy regression tests in the existing build, and compare against exact H2728 ARM64 artifact 15824211763 using the same dynamic ABBA.

## Feature impact

dual-rust-tcp: Auto decision candidate and Windows regression fixture; no promotion. Existing outer TCP-like/TLS-like, original TLS1.3 handshake, independent delivery, no outer HOL, existing one-shot frozen ciphertext repair unchanged. No defensive development, no physical deployment. Pending native Actions and actual business measurements.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"H2729 existing Auto actors use matched definite-loss lower bound for upward decisions; Windows test fixture initialized; no default or qualification promotion."}
```

H2729 initial feature-catalog run 47307745229 failed because this devlog used prose instead of the required machine-readable block. This documentation-only correction preserves source 2940acaf0810def9aae7ddb58c65bb5e6eea8ee5 and its already-dispatched native/ABBA run; no product changes or duplicate dispatch.
