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
