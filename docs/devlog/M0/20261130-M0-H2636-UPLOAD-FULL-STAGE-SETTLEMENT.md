# H2636 — Windows full-stage feedback settlement

H2634 Normal upload exact paired artifact: 431.16→597.01 Mbps, Linux ingress full 184241→151594, Middle bytes retransmitted 4.715%→2.462%, RTO 2→0; Windows ingress full 12413→5018. Game2/4 Maximum upload throughput regressed; do not qualify the whole candidate. H2634 Normal down candidate 2520 ingress rejects/retransmissions (baseline zero). H2635 independent frozen download runs are separate.

The H2633 stage already yields when generated tunnel output has been staged and held Middle input remains, but a full stage returns quantum_full and the outer Normal/Fixed/Auto loop can start a fresh Wintun capture before pumping held Middle. Preserve the still_ready hint; return to the existing turn whenever settle_before_local(staged.tunnel) is true, even after a full stage. No new queues, state machine, credit, wait, protocol, or Game change. Add direct/partial/full stage scheduling test.

Validation: native Windows build/test, then same-host C/B upload pairs Normal, Fixed Maximum, Auto, 120s single TCP, 400ms RTT, 0 injected and actual netem drops, MTU1460. Both arms use exact H2634 Linux artifact 15363810029; Windows baseline 15362647888, candidate current SHA. No Linux rebuild. Assess useful throughput, ingress losses, retransmission and CPU, not just reduced load. No qualification until actual results.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Windows full source stage returns to existing held Middle feedback service; experimental upload candidate only."}
```

Original source governance run46393243568 failed due to missing fenced feature-impact declaration; this documentation correction does not change the tested product source.
