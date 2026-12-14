# H2866 — H2864 partial acceptance and orphan W1D cleanup

H2864 run49193823725 three builds PASS and twelve exact TCP300 arms. Native x86 Normal GE0 up L4 281.24 vs279.39M, CPU/GiB53.58 vs55.21, ARM Fixed GE20 up L4 211.41 vs201.91M,73.74 vs76.52, tail4.49 vs1.33. All four L4 periods both endpoints published=completed pending0 full0. Windows Fixed GE20 up W1Q 169.00 vs174.63M,84.12 vs92.56, 1s gaps64 vs110, longest9.95 vs3.33; retain selected W1Q but tail open. Both multi-peer tests delivered 47 exact echoes and actual 4 routed IPs, candidate promoted; legacy wait12s expired before actual scheduled retirement16.583/17.282s. No completed handoff/Stop qualification. Windows Normal down failed twice pre-business, first explicit dual Find-NetRoute process timeout8s. H source governance PASS, checkpoint feature gate exit2 (121 tests OK), maintenance FAIL. Evidence log-derived; independent ZIP verification pending.

Delete now unreachable W1D direct inbox selection/storage, publish_to optional direct owner, test of retired W1D path, unnecessary lifetime on RxCommand. Keep normal shared channel and its existing bounded FIFO, wake, Wintun writer unchanged. W2 remains separately selected historical option; unrelated code not blindly removed. No changes to Linux runtime in this S. Reuse H2864 exact Linux binaries for uncompleted multi-peer plus audit H2860/2864 historical long gaps. New Windows build only for cleanup, Normal down fixture real three-sample route acceptance with reasonable deadline. No main merge/default changes.

```feature-impact
{"kind":"none","ids":[],"reason":"Remove unreachable W1D implementation after H2862 selection retirement; no selected behavior change. Scoped H2864 evidence."}
```
