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
