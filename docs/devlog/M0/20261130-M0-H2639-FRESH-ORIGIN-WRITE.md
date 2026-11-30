# H2639 — fresh origin write, avoid registration roundtrip

H2638 native x86/ARM passed, four ZIPs independently CRC/SHA verified, eight exact app/origin bytes/hash/EOF and joined Stop, actual netem drops0, identical Windows artifact. Evidence docs/evidence/M0/20261130-H2638-LINUX-INGRESS-RESULT.json. Normal up 462.34→677.66M, retrans bytes/sent3.22→1.42%, Linux full144873→99280, Win9076→384, max dwell83.8→41.9ms, RTO4→0. Normal down456.69→459.80M, Win full635→0. Fixed up345.01→344.39M, Linux full155→896; Fixed down231.51→215.66M, Win full1025→839, retrans1026→840. H2638 promising single AB, not universal qualification.

Existing linux_owner refresh registers newly needed OUT after TCP input, service consumes it via epoll, actual origin write then refresh may remove OUT. H2638 Normal up493984 ingress-first service turns; no actual epoll_ctl count, so cost hypothesis not root proof. Use existing pending_refresh ID and zero-wait grant: fresh ring bytes requiring new OUT trigger one existing nonblocking write before registration. Actual bytes consume ring/window; residual or WouldBlock retains original OUT. Same 32 event grant, one direct write uses one seat, skip duplicate OUT-only write for that flow, real read/error/hangup and other deadlines retain existing path. No extra queue, timer, thread, control, retry or TCP algorithm. Add actual socket regression. All Linux server carriers share owner.

Six same-VM 120s clean single TCP pairs at 400ms/1460: Normal up AB and BA, Normal down, Fixed Max up/down, Game2 Max up. Frozen Windows H2634 artifact15362647888 both arms; Linux H2638 x86 artifact15369935111 vs current. Native dual ISA and actual bidirectional tests. Judge ingress, retrans/RTO, throughput, CPU by app and outer, exact hash/EOF/Stop and netem zero. No acceptance before real results. No main merge or physical deployment.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Reuse existing Linux native origin write grant on newly received ring bytes without unnecessary writable registration roundtrip."}
```
