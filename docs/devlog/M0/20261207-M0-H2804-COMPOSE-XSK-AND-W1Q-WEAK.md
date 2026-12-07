# H2804 — compose only measured candidates, qualify Windows weak directions

Receive H2802 run47782088344: all three builds and five business jobs passed, independently verified five ZIP SHA256/CRC and 20 arms; full scope in H2802 evidence. L4 x86 259.15 ->344.81M (+33.1%) and combined CPU/GiB -23.5%; ARM 399.29 ->400M, combined CPU/GiB -8.5%, both C zero missing. Four COPY arms published/completed 20,068,301, full=0, pending=0; no full-ring completion wait exercised. One x86 C excess 1553 missing beyond Shared-TUN full, unlocated. W1Q same binary versus dual: 150M down same delivery -13.6% Windows unit CPU, uncapped down +5.6% throughput/-18.6% unit CPU; 300M up comparable throughput/-12.5% CPU but both ~1s incremental upstream p99, reverse only 5–12ms. Do not classify delay as Windows Wintun without evidence.

Linux two independent comparisons on each ISA: L5 = L4 baseline with existing L3 direct source toggle, H2780 frozen peer, both arms explicit XSK COPY and EDT off; L4 down = server-only XSK vs RAW same binary with frozen client, original shared multi-lease code, same downstream router netem. 400M Fixed P2 actual UDP, full CPU/offer/receiver and owned stop receipts; no new source credit control while full=0, no physical claim.

Windows W1Q versus dual same binary, Normal IID1 duplex and Fixed GE5 download on 25M offered; retain actual bidirectional delivery, tail and runner capacity. Separate Fixed 300M up diagnostic with 128B/100pps ordinary UDP, trace both arms: existing opt-in sampled source timestamp after Wintun read, M4 accepted-prefix result timestamp after submit, sampled seq and outer seq; original RX stage accepts 128B too. Join same-arm app sequence timestamp and Linux first receive. No exact physical send or absolute cross-OS clock claim, no default trace or new scheduling/feedback. Diagnostic job separate from clean performance acceptance. No default or wire changes, no external physical deployment.

H2803 feature-card correction passed but checkpoint run47782343527 failed governance structure: missing schema_version in H2799 JSON, source refs must match last_tested_source. Correct schema here; checkpoint uses only matching H2802 evidence. Do not rerun completed H2802 business jobs.

```feature-impact
{"kind":"updated","ids":["linux-raw-tun","windows-native-transport"],"reason":"Record scoped native L4 and Windows W1Q evidence, sample-only source-stage diagnostic and same-binary composition/weak qualification; no default or protocol changes."}
```
