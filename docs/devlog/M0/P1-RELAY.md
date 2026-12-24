# Linux P1 relay integration trials

Parent df2dcfcd. Branch experiment/m0-linux-tun-gso-p1. All candidates default OFF.
No changes to authentication, wire format, congestion algorithms or repair policy.

- WBD_P11_RELAY=1 on Linux client groups up to eight adjacent ready DATA frames for one known flow and direction inside the existing service turn. No wait, no extra worker. TCP verification, ACK and SACK stay per segment. Only relay and refresh move to the run boundary.
- WBD_P13_BUFFER=1 on both endpoints reserves 20 bytes during segment creation for IPv4 output including retransmit. Tests compare original bytes.
- WBD_P14_SOCKET=1 on Linux server reads origin into bounded TCP send storage. Reads retain current limits and readiness. No extra queue.
- A pre-existing nonblocking loopback test could observe EAGAIN on the unmodified parent. Pump to readiness within a bounded test deadline and retain content and EOF checks.

Build once per architecture with focused tests. Measure each switch independently against off on one host per pair. Check actual activation, exact TCP, UDP missing and latency, normalized CPU, shutdown and pressure. No promotion from unit tests. GSO logical input and FEC credit require independent evidence before changing accounting.

```feature-impact
{"kind":"updated","ids":["linux-raw-tun","dual-rust-tcp"],"reason":"Opt-in Linux relay, IPv4 storage and bounded origin read trials."}
```

## Paired checks

Pin both build run IDs to 95e0d8f41a1a7edcf6f7970c91f9daed293b248f. Check GH archive digests, inner hashes, manifest source and real switch readbacks. A is default and B is opt-in on identical binaries. ARM64 BA and x86 AB are separate native hosts. Each workflow runs one scenario, both arms sequentially. No change to system pace limits.
In addition to four isolated healthy tests, run both directions with fixed6 and the H2974 GE20 model on both router interfaces, 200ms each plus 20ms correlated jitter per direction. Apply impairment after setup. Full TCP plus 2Mbps 192B UDP, 60s. Combined B enables ready relay and headroom, plus direct socket receive on downloads. No GSO ingress in this set. Read back qdisc, actual loss, profile, hashes, EOF, CPU per delivered GiB, UDP p99 and last observed TCP counters. A single randomized pair cannot establish a performance gain.

Builds passed with the same product source. Both bundles are for Linux CI.
- ARM64 run 51603261619 artifact 17775153819 SHA256 cd69eb1c408329e8fa33336a127f7be62d2bbf3b52e8cb7c52b10830d81e1afc
- x86_64 run 51603261553 artifact 17776000174 SHA256 f5598f4ca1d0f17e41a12ee259c27f192a46d6fc9a1399964b42ca831aa945af

Start x86 AB with the same harness as ARM BA (2747ce82). Qualification is pending.

The first combined harness stores multiple independent witness lines under a single role and can overwrite prior observations. Merge distinct fields per role, keep all activation assertions and reverse pair order for GE20 only. Retain original workflow dispositions and use raw logs for separate analysis. No binary change. Both native build logs show 8 platform and 11 engine targeted tests passing on each ISA.

Repeat x86_64 GE20 in BA order using the same repaired evidence collection.

## Fixed6 GE20 write-ahead control

Early A and B logs show SO_SNDBUF 8388608 at the synthetic TCP writer. Both can out-queue the 65s drain window at about 0.6Mbps. Preserve failures. Repeat with the same unlimited sender and 128KiB SO_SNDBUF request only at the fixture, read back effective bytes. Keep 60s business / 65s drain, both directions GE20 with jitter, exact hash and EOF, original UDP cross traffic. This measures a different application queue and must remain a separate comparison. No product change.

Run the identical bounded writer on x86, retaining the same order as the x86 reverse run.

## Explicit CI scope

All eight P1 push callers now require a change to their own .github/p1-requests/<workflow-stem>.txt AND their existing commit marker on the P1 branch. Create the file or replace its contents with a unique request ID only when intentionally starting that case. E.g. .github/p1-requests/p1-test-ge20-up.txt with [ge-arm] runs only that ARM64 pair. Neither a docs edit nor a product push triggers an unsolicited P1 workflow. Shared runners remain workflow_call only. Repository governance is unchanged.

## Sustained path vs network transition

Original H2974 setup connects the actual business stream before applying GE. The Unix-local preface leads to sub-millisecond min_rtt snapshots throughout many nominal 400ms samples. Retain those for abrupt path changes. For the sustained-path pair only, apply GE20 before the real application TCP SYN and leave netem in place. Same product hashes, same bounded application write-ahead, no reset at the load gate, same deadline. Control setup remains separate. Explicit requests are limited to these two directions on each architecture.

## Native acceptance and disposition

All performance pairs use one Linux VM per scenario. A and B reuse the same frozen product. No direct comparison across VMs. The final evidence file is docs/evidence/M0/P1-RELAY-95e0d8f4.json. A stored action failure is never reclassified as a pass. Each arm retains its own application exit, byte and hash outcome. CPU/GiB includes bounded drain, while TCP rate counts only the business window.

### Healthy Normal Off

60 seconds, one unlimited TCP sender at the existing native 500 Mbps per-flow pace ceiling, plus 2 Mbps of 192-byte UDP. All 16 arms delivered exact TCP and no missing UDP, and stopped cleanly. All eight B arms witnessed the requested switch. CPU changes below are paired B relative to A, both endpoint processes together per delivered GiB.

| Isolated change | ARM64 BA | x86_64 AB |
|---|---:|---:|
| Client ready relay upload | +0.34% (51603895540) | -0.34% (51603999032) |
| Client ready relay download | -4.38% (51603895569) | -0.52% (51603999029) |
| IPv4 headroom upload | +0.38% (51603895594) | +1.26% (51603999018) |
| Origin direct read download | +0.80% (51603895682) | +0.05% (51603999034) |

Do not enable by default. One ARM download result merits a later independent repeat if download CPU is the target. The ARM client itself used 6.2% less CPU/GiB there, with 2,356,131 Middle frames in 585,204 ready runs. Uplink relay, headroom and direct receive have no repeatable material saving here. The x86 buffer VM was slower in both arms (444.4 and 445.1 Mbps). The earlier P1 TUN RX GSO trial remains a separate switch and separate result.

### Measurement limits

GE20 is a two-state per-direction loss model, good-to-bad 7.10714%, bad-to-good 25%, bad loss 90%, good loss 0.1%. Netem uses nominal 200 ms per direction with 20 ms Pareto-normal jitter, 50% correlation. Test setup uses a healthy authenticated tunnel. Single flow, Linux endpoints only. Middle counters are sampled once per second. Retransmitted bytes are Middle TCP bytes, distinct from outer repairs and FEC parity. DSACK is evidence of duplicates, not an exact avoidable-retransmit count. The TCP_INFO all-time minimum can be sub-ms for a warm start even as BBR updates its own minimum. In 51603895543 the BBR sample read 142.72 microseconds initially and 373.24 ms at sample 10.

P1.2 native GSO delivery and P1.5 new FEC credit accounting remain unimplemented. Current GSO splits under per-segment route liveness and queue credit. FEC already bounds direct ingress against pipeline slots. Moving either boundary requires evidence it limits the target, plus typed accounting for generated data, control and generation changes. No extra controller, crypto change or new wire format in this trial.

### Sustained Fixed6 with GE20 from the business SYN

Both directions have GE20 and nominal RTT 400ms. The writer requested 128KiB SO_SNDBUF, read back 256KiB. Actual traffic profile includes 2Mbps UDP in the TCP direction. Both product logs show applied fixed profile 6. Every sustained pair passed the archive, path, profile, readback, TCP byte counts, hashes and EOF checks. No missing full one-second TCP bins. A full-gap measurement is still needed alongside one-second bins. B is the combined experiment defined above.

| Run | Host and direction | TCP Mbps A to B | CPU/GiB change | UDP loss B | UDP sampled one-way p99 B |
|---|---|---:|---:|---:|---:|
| 51605070235 | x86_64 up | 131.137 to 133.894 | -0.54% | 0.1024% | 219.132ms |
| 51605070168 | x86_64 down | 262.064 to 267.855 | -0.76% | 0.1549% | 219.566ms |
| 51605062750 | ARM64 up | 196.223 to 201.661 | -1.21% | 0.1114% | 221.676ms |
| 51605062858 | ARM64 down | 238.030 to 239.660 | -0.68% | 0.1165% | 220.151ms |

A single randomized pair per direction cannot establish a small CPU gain. Maximum observed TCP no-delivery intervals in B are 0.762 to 0.861s, including startup. These tests do not prove that every window is free of stalls. The higher B UDP loss in three of four pairs also warrants caution.

### Network change deserves separate work

With the original actual 8MiB fixture sender buffer and a sudden switch from local RTT after the preface to GE20, 7 of 8 paired runs failed to drain at least one arm within the deadline. Raw evidence shows timeout and incomplete delivery. Do not report those arms as successful or as demonstrated content corruption. The bounded writer controls backlog, with no change to TCP pacing or the scheduler. Retain the measured business-window rate independently of EOF.

Check the Middle sender at the onset of impairment before considering more hot-path changes. In 51604567412 B (abrupt ARM download), in-flight median is about 27.8 kB and sampled pacing rate 81.1 kB/s. At 400ms, that flight supports roughly 0.56 Mbps. In 51605062858 B (sustained ARM download), median in flight is about 12.86 MB. Queue drops at the TUN do not explain this difference. Investigate the first loss/reordering episodes, ACK delivery samples, DSACK, recovery exit, and bandwidth estimate together. Check for bias from first small transfers at local RTT. Do not assume the BBR minimum stays stale. A clean next control would ramp delay without loss, then independently introduce jitter and GE. Preserve the original sudden transition as a regression case. Keep all switches opt-in. No default or main-branch change.

Bounded transition controls all finished with exact TCP on both arms (51604567404, 51604567412, 51604571019, 51604571034), but only 0.387 to 0.802 Mbps across the eight arms. Sustained GE20 router observations span 19.923 to 20.211 percent across directions. One sustained x86 download control had two client queue-full drops. All four sustained candidates had zero client and server queue-full drops. Last sampled Middle retransmitted bytes divided by bytes sent for sustained B were approximately 0.028 to 0.071 percent. This metric excludes outer repair packets.

The path filters were verified on 46d6c238 (only governance run 51604709573) and the two explicit sustained-path requests. All 24 performance runs are accounted for, including partial arms. No physical deployment or promotion.
