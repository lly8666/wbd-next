# H2666 — isolate Linux FEC owned-delivery change

## Purpose

H2665 changed the Linux authenticated FEC-to-Middle-TCP handoff from a borrowed byte slice plus callback-side clone to an owned `Vec` moved into the existing bounded ingress. It also added the Windows-native owned-frame delivery path. H2665 Windows results include H2664 BBR1 changes, so they do not isolate the ownership change. This experiment isolates the Linux part of H2665 against H2664 on one native ARM64 runner.

## Frozen comparison

- Baseline product source: `ff0ad4e1aa0a660434478535fdd3bc6de89443d1` (H2664).
- Baseline native ARM64 bundle: run `46572825710`, artifact `15451271172`, manifest verified as `aarch64`, `rust_native_fec_acceleration=true`.
- Candidate: current H2665 product source `f3e466659f9afe57f1bea85c37692c740fcebe9a`, plus this experiment-only workflow commit. No product source change is introduced by this experiment.
- Runner: `ubuntu-24.04-arm`; prior H2664 artifacts identify 4 visible CPUs, Neoverse-N2. All B/C arms in each case run on the same current runner.
- Network: same native namespace fixture, 400ms RTT, 5% IID loss, same FEC profile, exact application bytes/hash/EOF and owner Stop checks.
- Each case repeats in C/B/B/C or B/C/C/B order, depending on direction. No cross-runner speed comparison.

## Cases

1. Fixed upload 5%: exercises the Linux server-side FEC receive/owned-delivery path.
2. Fixed download 5%: exercises the Linux client-side FEC receive/owned-delivery path.
3. Normal download 5%: no FEC control, checks that the callback signature change does not regress the non-FEC path.

## Measurements and interpretation

Collect exact business goodput, per-process and combined CPU-s/GiB, Middle TCP `bytes_retrans/bytes_sent`, timeouts/recovery, maximum receive gap, ingress-full/dequeued counts, service dwell, and PAWS `other_rejected`. The normal control helps distinguish a general TCP/BBR effect from the FEC owned-frame path. Keep the H2664 BBR change constant across B/C.

This is a diagnostic/qualification run, not a product promotion. Adopt the H2665 ownership change only if both Fixed directions show a repeatable CPU/queue benefit without business-goodput, retransmission, or continuity regression; the Normal control must remain within observed run noise. No FEC wire format, repair scheduling, TCP state machine, pacing, outer transport, TLS, or queue capacity is changed.
