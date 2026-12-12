# M0 H2814 — native Linux Recovery acceptance and handoff recovery

User authorized read/write Linux adaptation and six parallel Actions, then acceptance and restoration of H checkpoints. Last existing experiment cursor H2813, main cursor H2586; subsequent experiment work lacked H updates. This recovery covers the known late experiment HEAD without retroactively renumbering intermediate commits or changing historical verdicts. Registry still assigns M0-DUAL-RUST-TCP and the same experiment branch/PR80. No main integration.

- First Linux native run [48990368821](https://github.com/lly8666/wbd-next/actions/runs/48990368821), product/fixture 6861154f7828c231770a7ab7cf6648ced87e5933: 48/48 MEASURED_EXACT, fixed-delay GE0 clean, GE20 gap improvement especially download; mixed upload. See docs/devlog/M0-LINUX-RECOVERY-GE0-JITTER-20261213.md.
- Matched jitter run [48995929565](https://github.com/lly8666/wbd-next/actions/runs/48995929565), fixture e1656cbfcd7ec9254a0655bb2874bce13064eaab, exact reused product 6861154f7828c231770a7ab7cf6648ced87e5933: 24/24 exact, no qdisc drop, no zero receive second, no observed TCP RTO, no Recovery armed/generated. OFF/ON throughput 221.41/219.45 Mbps, endpoint CPU 79.65/80.11 s/GiB. Normal retransmission last-sample 52/359, one ON arm 320, not caused by an untriggered Recovery. Six artifact IDs and all per-run metrics in docs/evidence/M0/20261213-H2814-LINUX-RECOVERY-GE0-JITTER-RESULT.json.
- Scope: Linux x86 namespace real product, not physical or ARM. Windows zero-drop RTO issue not reproduced even with matching jitter; OS-specific path is a stronger candidate, not proven root cause. Different topology/frozen builds still matter. No default change.
- Governance main check 48995929506 PASS; maintenance 48995929515 FAIL (two historical fixture scope assertions and one substring error), no rewrite or false green. ZIP not independently audited. Original Windows GE20 failed pair and earlier fixture failures remain unchanged.

Next H2815 intent: inspect already captured Windows GE0 upload evidence, frozen Windows/Linux source and actual native attempt / original range / authenticated ingress / covering ACK receipts. Identify which boundary first fails; only then choose one discriminating experiment, avoid repeat of already complete six screens. Preserve user performance priority, no defensive development/new timer/controller, no wholesale branch merge.

```feature-impact
{"kind":"none","ids":[],"reason":"Scoped result and recovery handoff only; no product change or default promotion."}
```
