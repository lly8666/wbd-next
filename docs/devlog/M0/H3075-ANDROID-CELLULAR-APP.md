# H3075 Android cellular application repair

0.3074 server connection failure was a settings issue per operator. Separate open symptom: an app works over Wi-Fi but not mobile data while connected. Dual-stack interfaces alone do not identify the resolver family or transport.

- Keep app IPv6 egress rejected. Native IPv6 can carry the outer connection. Auto Start and both reconnects prefer compatible verified default networks, including IPv6 cellular for a hostname.
- Follow-system keeps its behaviour. Select 隧道解析 for the cellular test. In managed DNS, plain UDP/TCP 53 for a current-profile selected UID and NetID, addressed to an advertised IPv6 DNS server, terminates at ::1. Same IPv4 upstream policy and empty AAAA. No general IPv6 exception. Active/strict Private DNS and app-encrypted DNS remain independent. Journal exact rules, withdraw before listener close and recover on next launch. Unsupported kernels retain IPv4 after verified rollback.
- Normal / Game counters live in memory on existing Health ticks. Fixed DNS reply and admission events omit names, addresses and credentials. No protocol or timeout changes.
- Physical comparison remains open. Verify namespace controls and cleanup, both APK architectures, then independent stock AVD traffic. Compare the same app with a cold connection each on Wi-Fi and mobile data. Check DNS mode, DNS6 local status, A reply and playback. UDP echo and UI alone cannot demonstrate QUIC or video.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Repair selected-network managed DNS, cold underlay selection, live counters and admission diagnostics. Keep app IPv6 blocked."}
```

First kernel run 50457603317 failed on the positive selected UDP6 probe. Add failure-only counters inside the isolated test namespace. Reduce feature card below its size limit after 50457603488.

50457705892 demonstrated one matching UDP REDIRECT followed by one non-loopback interface REJECT. Account for a rewritten ::1 destination even when the filter sees the old device, keeping all remote IPv6 denied. Exercise the production guard and prior-owner exact cleanup. Catalog 50457705964 passed.

50457861737 passed selected TCP/UDP to the local dual-stack DNS service, other mark, other UID, other destination, blocked external port, protected relay, and exact cleanup including the older rule shape. This is an isolated kernel control. Freeze a fresh qualified package with those rules and the Android DNS status/report assertions.

## Fixed source results

Product dc3debdc71e9cc56cc1bebdc0e48355f1614d73e. [50458003634](https://github.com/lly8666/wbd-next/actions/runs/50458003634) built and verified both APKs, Linux peer, local IPv6 relay A/AAAA, parser, host selection and signed UI. [50458003597](https://github.com/lly8666/wbd-next/actions/runs/50458003597) passed Linux namespace scope, TCP/UDP local-only DNS and IPv6 guard retirement. Real handset playback NOT_RUN. Later Android controls 50469009548 and 50470544019 show UID and shared-cache gaps. Android prototype 50469778142 failed because the stock guest had no ip6tables nat table. Treat IPv6 local DNS as capability-dependent and never widen the UID scope.
