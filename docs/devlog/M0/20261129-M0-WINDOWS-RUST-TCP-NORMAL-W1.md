# M0 W1: Windows Normal native TCP first increment

User authorizes write, prioritize Windows Normal; share Linux TCP logic and use Wintun/WinXDP without changing outer TCP-like/TLS-like/TLS1.3 handshake. Destination IP, never domain nationality, is final routing authority. Direct should reuse only useful native pieces; retire FakeIP/synthetic listener rather than maintain a compatibility architecture.

- Shared ClientOwner extracts Linux flow map, native admission, deadlines, wire and probe counters. Linux delegates to it; server epoll/socket handling stays platform-specific.
- Windows Normal TX owns ClientOwner. RX remains sole Wintun writer; batched authenticated middle input and actual Wintun attempt receipts cross existing TX/RX boundary. XDP generated TCP uses the original ready M1/M3 and batch submit; no new workers. One-shot high-resolution Windows timer is owner deadline, not periodic polling. No TCP ordered delivery added to outer.
- This increment covers Normal all-tunnel, not complete Direct/FakeIP retirement or other Windows modes. No compatibility fallback introduced. Existing old Direct/config code remains for subsequent replacement.
- A: frozen WinXDP Windows 569b51a / 46097895116 + historical Linux transparent BBR splice. B: exact new Windows build + accepted Linux native server f3cbdcc / 46265376707. Both WinXDP, original signed driver package, same WSL host per quartet, 250 Mbps offered download, 200ms one-way, 0/1% loss, 60s. CPU 9V45 qualification independent of S diagnostic. Preserve actual application hash/EOF/Stop, native admission and wire/ACK counters, per-process CPU/GiB, qdisc, XDP and ingress receipts. No performance conclusion from build alone or offered rate.
- Native build/test and shared Linux regression requested by source push. No measured W1 result yet.

## Exact source push

Product SOURCE 6beec94de6bec2c2b34a532e927d5525b341f965; Windows run 46271836022 and Linux native regression 46271835601 observed in progress. Feature catalog 46271835539 failed because declaration was not fenced; correct documentation only; do not redispatch product jobs. No business result yet.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Shared client owner and first Windows Normal Wintun/WinXDP native TCP integration, unverified; retain scope and existing outer contract."}
```

