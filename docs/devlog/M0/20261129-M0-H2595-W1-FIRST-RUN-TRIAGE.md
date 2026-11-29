# H2595 W1 first run: distinguish test red from product failure

Exact source 6beec94. Windows run 46271836022 compiled the native test binary: 379 pass, one fails in an existing FIN-WAIT-2 test at test_now() - 3600s, Windows Instant underflow before TCP tick. All three W1-specific tests passed. Release build and real pressure never ran; empty coverage is downstream. Fix test using existing freeze/advance, assert disabled deadline before/after; no production change or gate bypass. Re-trigger exact-source Windows workflow, normal Linux regression remains enabled. No Windows product PASS.

Linux run 46271835601 all 11 jobs successful: 376 core + 8 path_budget + 1 native Game clock per ISA; 9 actual lane cases. Decoded log/status review, not independent raw ZIP/hash review. Prior H2593 evidence retained separately.

Governance 46271835580 832 tests, 3 failures/2 errors from prior d8ea1c9 failed evidence mixed into f3cbdcc live refs. Keep historical evidence intact; current cursor points only to exact reviewed source record. The first feature-impact omission was corrected previously. No governance test or guard changed.

Frozen Windows A build 46097895116 succeeded, coverage did not; no claim that baseline already qualified. Same-host actual receipts required. See docs/evidence/M0/20261129-H2595-W1-FIRST-RUN-TRIAGE.json.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Record exact W1 native test and Linux scoped regression; fix portable test clock only; Windows real business NOT_RUN."}
```
