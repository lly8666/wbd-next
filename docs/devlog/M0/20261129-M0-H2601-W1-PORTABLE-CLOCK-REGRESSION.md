# H2601 native Linux recovery and portable Windows test history

Exact e598abb: Linux x86/ARM each 376 core + 8 path-budget + 1 Game M4 clock pass; all 9 native continuity jobs green, both governance runs green. Game call-site correction resolved prior compiler failure. Windows test executable compiled; 378 pass / 3 fail, all `overflow when subtracting duration from instant` in keepalive test history (invalid_segments_do_not_refresh_liveness, keepalive_runs_in_fin_wait_states, released_fin_wait_2_leaves_it_to_the_timeout). Release and all pressure jobs not run; coverage failure dependent. See docs/evidence/M0/20261129-H2601-W1-PORTABLE-CLOCK-REGRESSION.json. No new product performance conclusion.

The existing test clock is real Instant plus thread-local skew, with freeze/advance already available. On young Windows runners the keepalive fixture subtracts 300s+1s before the representable clock origin. Seed that interval before constructing either endpoint. Review the other direct test_now backdating sites in conn.rs: FIN-WAIT2 tests (60s), zero-window late timer (MAX_RTO+49ms), quick ACK idle (2s); seed those histories too. Prior disabled FIN-WAIT2 test already uses forward advance. All changes in cfg(test) only; original assertions and elapsed intervals unchanged, no production timers changed, no tests ignored. Rerun focused Q0 and W1, not broad matrix. Linux production candidate unchanged, new exact native regression requested automatically by existing paths. No duplicate dispatch, no algorithm or outer-protocol changes.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"H2601 only cfg(test) clock history; no production feature behavior changed."}
```
