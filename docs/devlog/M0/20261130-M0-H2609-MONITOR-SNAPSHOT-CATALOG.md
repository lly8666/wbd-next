# H2609 catalog follow-up

2029c51 source governance run46333660315 failed `declared feature card not updated: dual-rust-tcp` because the scalar Copy fix edited a feature-impact-bearing log without updating its card. Correct card here; no product code or test fixture changes; do not rerun product experiments solely for documentation. Windows exact 2029c51 run46333660256 and Linux run46333660332 remain the relevant tests. Original bc61f15 and its runs remain visible.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Document owned scalar copy correction and exact pending test source; no additional runtime behavior change."}
```
