# H3067 Windows local SYN MSS alignment, separate from FEC

Original exact readback: Windows local sender did not negotiate timestamps, while inner Middle normally uses the padded 12-byte option. Both reported an MSS of 1335; realized floor was 1335 local versus 1323 middle. That mismatch can create small remainders at the relay with NODELAY, but average payloads and packet counts alone do not establish that the packet deficit consists of 12B frames.

Test-only policy changes only the Windows Normal/Fixed/Auto local SYN-ACK advertised MSS when the local SYN did not offer timestamps; cap at known middle inner IPv4 timestamp payload budget. Timestamp peers, middle SYN MSS, routes, TUN MTU, NODELAY, outer agreements, all Linux behavior and Game keep existing semantics. No extra batching or waiting. Count actual driver-confirmed inner DATA sizes on fixture port once at Stop in the same diagnostics build. A/B uses the same Windows and Linux product bytes for both Windows arms, FEC idle change explicitly OFF. Unit requires 1335/1323 in local plain variants, timestamp local unchanged and middle SYN still 1335.

Use real same-runner Windows AB/BA UP/DOWN browser outcomes, paired on both runners, with client+server process CPU, hash and Stop. Analyze very small (<33B) DATA segments, approximate payload bytes per emitted segment, repair fulfillment and application results separately. Keep frozen/no-selection policy until verified; the hypothesis may be right without a material performance benefit.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Isolate the possible Windows upload payload misalignment in the local SYN advertisement without changing TUN MTU, Middle MSS or FEC dispatch, with same-byte causal experiment."}
```

## Linux paired review and final disposition

Independent Linux baseline artifact 17216813396 (H3065): final nontrivial per-flow snapshots show local 28, client Middle 28 and server Middle 29 flows, all MSS 1335 with timestamps negotiated. Aggregate source data per DATA segment of the nontrivial snapshot series: Linux local 1287.5 bytes and client Middle 1295.1 bytes (end-of-flow observed proxy counts including loss/short writes, not a packet histogram). Both Linux legs already budget the padded timestamp from an otherwise equal MSS; the Linux server-to-origin leg delegates to an ordinary kernel socket. No evidence for a mechanical Windows reduction on Linux. Only a separately demonstrated peer/leg-specific timestamp or PMTU asymmetry merits action.

With main FEC fix held default-on, H3068 AB+BA confirmed the Windows 1-16 byte segment drop and a resource/throughput upload gain, but also repeated net processor cost increases in download. Keep MSS trial opt-in in instrumented Windows builds, not enabled by default on any platform. See the actual [paired BA](https://github.com/lly8666/wbd-next/actions/runs/50281937964/job/155093155366) and [evidence package](../../evidence/M0/H3068-WINDOWS-DEFAULT-FEC-BROWSER-PARTIAL.json).
