# H2667 — repeat the two Windows weak-loss regressions on one runner per case

## Why

H2665's six Windows W3 jobs completed with exact business bytes/hash/EOF, but each case ran only C then B once. The two concerning cases need a repeated within-runner comparison:

- Normal download, 5% IID, 400ms RTT: C 14.89Mbps vs B 56.20Mbps, while Middle retrans bytes stayed near 5%. This is a non-FEC control and points at BBR/receiver-window behavior or run-order variance.
- Fixed upload, 5% IID, 400ms RTT: C 188.29Mbps vs B 193.25Mbps, but Middle retrans was 9.061% vs 2.432%, with ingress-full pressure on both ends. This mixes the BBR and owned-FEC changes.

## Test design

- Frozen baseline: H2663 source `22180086758e8629e826b4876a3f7f4e4e9d828b` and its existing frozen Windows/Linux artifacts.
- Candidate: current H2665 product source `f3e466659f9afe57f1bea85c37692c740fcebe9a`; the H2667 commit changes only test harness/workflow, not product code.
- Scenarios: `normaldown-l5` and `fixedup-l5`.
- Each scenario runs C/B/B/C on one Windows runner VM. Record its actual AMD EPYC SKU, physical cores, logical processors, and reported clock; never compare absolute values between the two jobs.
- Preserve the same WSL2 Linux server/client product pairing for each arm. Verify the server and Windows binary source identities for all four cases.
- Keep the 400ms RTT, 5% IID loss, 20ms jitter, one lane, FEC profile, workload duration, and drain budget unchanged.

## Required receipts

For every arm, retain exact business bytes/hash/EOF, Windows and WSL product CPU-s/GiB separately, combined CPU-s/GiB, Middle TCP `bytes_retrans/bytes_sent`, `total_retrans`, timeouts/recovery, BBR phase/cwnd/pacing/bw, ingress-full counts, ingress service dwell, and maximum receive gap.

## Decision

- If Normal download reproduces a large C regression in both C positions, isolate/fix the BBR state/window behavior before adoption.
- If Fixed upload reproduces high ingress-full and retransmission, classify the full events by DATA vs ACK before changing service scheduling.
- Do not enlarge queues, change FEC redundancy, add wait timers, or merge the BBR/owned-FEC changes based on this run alone.

## Harness note

The first trigger, run `46581227711`, did not reach product measurement: the WSL offline install step expected `wsl-prereqs`, but the run had neither downloaded nor reused that directory. This is a test-workflow prerequisite error, not a product failure. The two CPU-gate receipts both reported EPYC 7763; `SKIPPED_CPU` applies only to the separate H2476 CPU eligibility gate and does not itself skip W3 static measurement.

The corrected trigger adds `[w3-frozen-wsl]` and reuses the pinned H2646 prerequisite bundle. Corrected run: `46582307446`. Wait for both W3 jobs to finish before drawing a product conclusion.
