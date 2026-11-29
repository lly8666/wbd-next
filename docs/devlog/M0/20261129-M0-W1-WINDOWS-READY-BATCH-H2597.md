# H2597 W1 Windows ready-service correction

User: freeze Linux server; continue product development and run new 180s A/B matrix. No Linux code, CC, ACK algorithm, WBD outer TCP-like/TLS-like/TLS1.3, FEC or opportunity repair change.

H2596 D zero-loss case0: Windows generated 99604 Middle pure ACKs, XDP published/completed 103378 total physical frames, Linux reverse post-netem qdisc 103340 packets, server owner ~49.7k Middle ACKs consumed; XDP RX drops/credit limits and TCP ingress_full zero, local_peak=24 tunnel_peak=2. Thus a client ready-service defect is concrete but cannot alone explain all observed reverse feedback discrepancy; do not claim full root cause or modify frozen Linux server.

Original Windows adapter stopped its 32-input pump whenever any first tunnel packet existed, so ACK2 terminated each pump after one/two inputs; native stage counted consumed local ACK and generated output against the same XDP credit even though local consumption uses no descriptor. Replace emptiness gate with existing BATCH ready capacity, separate Wintun input quantum from actual XDP credit, treat a full source batch as genuinely ready. No wait-to-fill, new queue, new worker or larger ring. Existing local return capacity, one Wintun writer and physical lane semantics unchanged. Native test exercises real common owner and checksum-valid input generating a full ready response batch. Existing experiment probe now records actual pure-ACK attempts and copied prefix plus generated batch size/queue occupancy once per second during existing turns; Stop includes exact totals. Not a new feedback controller. Compare client core-generated ACK, native attempted/copied and frozen Linux consumed ACK with actual qdisc evidence; retain any residual delay/loss.

Next exact-source workflow triggers four simultaneous conditions (0% qualified CPU, 1% any CPU, 3/5% each-way 20ms normal jitter any CPU); same host sequential AB 180s each, unchanged A frozen BBR and B frozen Linux Rust server. No performance result yet.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Correct Windows native ready service and actual ACK submission accounting; no Linux or outer protocol change; native and real AB pending."}
```
