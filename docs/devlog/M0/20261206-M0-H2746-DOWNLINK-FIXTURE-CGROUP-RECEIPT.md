# H2746 — correct native capacity fixture host metadata receipt

H2745 fixture run47595698745 both ARM64 and x86_64 prepare failed after exact frozen product verification, install and py_compile at mandatory `cat /sys/fs/cgroup/cpu.max` (path absent). No bare capacity or product business executed. Original job logs and artifact IDs in docs/evidence/M0/20261206-H2745-DOWNLINK-PREPARE-RESULT.json; not a product failure. Capture /proc/self/cgroup, /proc/self/mountinfo and only actually present CPU quota files; no assumption of v2 or unlimited quota. No workload or business checks modified. Reuse exact H2744 frozen binaries, identical six-leg order and bare brackets, both native ISAs. Core native run47595698651 separately in flight; no duplicate dispatch. H2746 workflow change only, NOT_RUN.

```feature-impact
{"kind":"none","ids":[],"reason":"Fix H2745 test-only host metadata path assumption; no product/acceptance change."}
```
