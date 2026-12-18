# H3067 Windows local SYN MSS alignment, separate from FEC

Original exact readback: Windows local sender did not negotiate timestamps, while inner Middle normally uses the padded 12-byte option. Both reported an MSS of 1335; realized floor was 1335 local versus 1323 middle. That mismatch can create small remainders at the relay with NODELAY, but average payloads and packet counts alone do not establish that the packet deficit consists of 12B frames.

Test-only policy changes only the Windows Normal/Fixed/Auto local SYN-ACK advertised MSS when the local SYN did not offer timestamps; cap at known middle inner IPv4 timestamp payload budget. Timestamp peers, middle SYN MSS, routes, TUN MTU, NODELAY, outer agreements, all Linux behavior and Game keep existing semantics. No extra batching or waiting. Count actual driver-confirmed inner DATA sizes on fixture port once at Stop in the same diagnostics build. A/B uses the same Windows and Linux product bytes for both Windows arms, FEC idle change explicitly OFF. Unit requires 1335/1323 in local plain variants, timestamp local unchanged and middle SYN still 1335.

Use real same-runner Windows AB/BA UP/DOWN browser outcomes, paired on both runners, with client+server process CPU, hash and Stop. Analyze very small (<33B) DATA segments, approximate payload bytes per emitted segment, repair fulfillment and application results separately. Keep frozen/no-selection policy until verified; the hypothesis may be right without a material performance benefit.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Isolate the possible Windows upload payload misalignment in the local SYN advertisement without changing TUN MTU, Middle MSS or FEC dispatch, with same-byte causal experiment."}
```
