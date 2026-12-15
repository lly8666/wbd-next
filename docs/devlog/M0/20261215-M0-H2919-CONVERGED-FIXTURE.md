# H2919 — migrate deterministic controls after H2917 compile failure

H2917 exact 263939a8c18f3888ca81467753f4ba8cd3ede968 run49326961086: both native core stages failed with E0609 in conn_seeded_controls.rs:525–526, references to retired middle_recovery_probe and middle_recovery_probe_budget. Both original job logs inspected (151785317925 ARM, 151785318474 x86); release build and all 56 performance periods skipped, no artifacts. See docs/evidence/M0/20261215-H2917-BUILD-FAILURE.json. This is our H2917 fixture migration omission, not a measured transport regression. Preserve failure; no repeat on broken source.

Only test fixture and qualification workflow changes: construct actual selected Middle recovery profile before handshake so BBR option, warm-up and native first admission accounting are real; retain OFF/F-RTO controls, exact stream/EOF-equivalent completion and owner receipts. Replace Mode1-specific exact single-probe count/timeout timing assertions with current-policy small-flight budget, repeated oldest loss, fixed-time loss with actual extra repair and isolated alarm preserving fallback, clean/reorder/covering ACK-only controls. Longer 128-segment case funds repair with actual admitted DATA; no invented first bytes or bypass. Test migration not a claim of measured benefit. Production conn/flow/BBR unchanged from H2917. Same exact frozen Mode9 source H2915 (run49317737003), unchanged 14-job/56-period matrix and gates. No default promotion, Auto testing, main merge or physical change. New source NOT_RUN.

```feature-impact
{"kind":"none","ids":[],"reason":"Deterministic fixture migration and exact qualification retry; no product change."}
```
