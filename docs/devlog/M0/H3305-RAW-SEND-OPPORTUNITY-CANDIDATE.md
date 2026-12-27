# H3305 — bounded actual RAW send-opportunity candidate

Base `c6233ce0d693440d19b7c8e32d9a6badc9184937`. User requests priority for real RAW send capacity and backpressure, drawing on mature architecture while avoiding unnecessary complexity. Reuse the completed experimental scratch branch; no central product promotion without actual qualification.

## Why previous Linux figures are not a RAW comparator

Current GoFlow::open_tx uses Android IPPROTO_RAW and Linux routed L4/XSK by default (IPv4 true RAW only in explicit fixture). The Linux H3302 single-direction report tested default routed L4, not RAW. Core BBR1/SACK/RTO/FEC/owner policies are shared, but kernel transmit-resource semantics differ. H1267 actual old Linux RAW experienced EAGAIN and seconds without copies; H2719/H2720 corrected stale socket adjustment, yet actual effective send buffer 212992→2097152 did not improve GE20 delivery or M4 noncopy. H3285 Android actual same scoped FD did not accept records after high ~229KiB socket write memory for >60s; bounded same-scope replacement restores real copies, does not prevent pressure. H3302 Android Fixed6 had 9.8402% UP and 8.829% corrected DOWN logical retry; Game2 UP .3226%, DOWN 7.516%. Original UP fixture also shaped origin ACK return, so measure in the corrected outer-only topology, not infer device-specific degradation.

## Design

Borrow BQL/DQL's bounded producer feedback and TSQ's avoidance of excessive kernel egress queues, plus nonblocking POLLOUT readiness. See Linux [networking driver API](https://docs.kernel.org/networking/kapi.html), [DQL](https://github.com/torvalds/linux/blob/master/lib/dynamic_queue_limits.c), [TCP Small Queues](https://docs.kernel.org/networking/ip-sysctl.html), [poll(2)](https://www.man7.org/linux/man-pages/man2/poll.2.html). These are principles, not claims of driver completions: RAW positive sendmmsg prefix is kernel copy only, POLLOUT means opportunity, and SIOCOUTQ measures socket write memory rather than packet descriptors. No new fixed wire Mbps cap, enlarged global buffer, per-packet syscall, queue/thread, authentication, FEC or TCP state algorithm. Healthy complete sends retain original budget. Actual partial/zero prefix reduces next-turn opportunity and real readiness reopens controlled batch; recover gradually on complete real copies. H3285 fault threshold, scope/Stop/PN/AEAD settlement and bounded recovery remain. Avoid blocking receiver/local processing or falsely treating an unsubmitted source as actual wire delivery. Candidate selector WBD_H3305_RAW_CREDIT=1 only real RAW Normal, explicit 0 observes old path. Unset OFF. Linux AF_XDP, Windows, Game are not changed by this first candidate.

## Validation

Exact source Linux native x64/ARM64 and Android x64/ARM64 no-probe product build, targeted opportunity/positive-prefix/no-credit/recovery regression. Same-runner independent UP and DOWN real Normal Fixed6 GE20/400ms, no physical or application rate cap, RAW 0/1 matched; Linux actual backend proof and independent L4 reference, Android stock API36 x64 AVD actual app UID, corrected flower shaping outer only with positive no-drop origin bypass. Original data source/FEC repairs copied/noncopy, resource-witness/TCP retry/CPU/UDP/ping and hash/EOF/Stop recorded. No physical-handset conclusion. This is a candidate; no test results yet.

```feature-impact
{"kind":"added","ids":["raw-socket-send-opportunity"],"reason":"Optional actual RAW-only send opportunity and backpressure candidate. Shared production AF_XDP and Windows unaffected; real paired qualification pending."}
```
