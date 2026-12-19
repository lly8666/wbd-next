# H3084 shared business TCP budget on an authenticated carrier replacement

0.3083's captured IPv4 warm Fixed6 failure
[50517005827](https://github.com/lly8666/wbd-next/actions/runs/50517005827):
mode applied on a ready session, DNS and three sizes of UDP succeeded;
two 6,553-byte TCP uploads reached the owned origin and it completed the
echo, while the client saw 0 reply bytes before its deadline. A 137-byte
bidirectional probe and the returned Normal Off were successful.

An existing logical-lease TCP owner reused across carriers received the
new carrier's payload MTU as an attach argument, but only logged it when
the owner was reused. A new flow in that reused object could still use
the previous carrier's send/receive sizing. Use the existing carrier
budget when the published generation borrows the owner. Adjust only
new flow admission; do not tear down sockets or rewrite existing flows'
negotiated MSS, and do not change the old owner's state while B is
pending. No new per-packet checks or change to the outer MTU, original
TCP-like/TLS handshake, authentication, IPv6 policy or FEC profiles.

This is a candidate causal fix. Require exact TCP reproduction and use
matched server firmware if the server is the affected transmitting side.
Never infer either direction from APK build, UDP, or Ready alone.

```feature-impact
{"kind":"updated","ids":["android-root-client","normal-off"],"reason":"Refresh only new business TCP flow sizing on a published carrier transition, preserving the reused authenticated lease owner and existing data and protocol behavior."}
```

## Qualification results

- Frozen product: `c11a769810235f2b2908f7ac677d2d96c6ce3e2f`. Frozen test-only replay:
  `a52e02fc0c108ca287813884300b552b687c7fa1`.
- [Android 16 mode replay](https://github.com/lly8666/wbd-next/actions/runs/50518444895):
  the same installation took Normal Off → Off → Fixed6 → Off, with the fixture
  waiting for actual prior service-generation retirement before attempting a
  fresh transition. Server generations 3 and 4 refreshed the reused logical
  owner budget **1279 → 1265 → 1279**. The exact previously failing 6,553-byte
  probe returned a complete body, byte match and EOF (4 ms in this run);
  DNS and UDP at 47/1200/1232 bytes passed, and Stop removed each owned TUN
  and DNS redirect. Game2/4 FEC Off cold and same-installation mode
  switching each passed actual UDP/TCP. The warm Game fixture still
  observed four deliberate protected-epoch admission refusals before
  retirement; the service admission limits were not changed.
- [Android 16 outer IPv6 Fixed6](https://github.com/lly8666/wbd-next/actions/runs/50518444926):
  ordinary IPv4 TCP (65,573/131,101 bytes, hash and EOF) and four UDP exchanges
  passed while the scoped ordinary App IPv6 rule was effective; the excluded
  application control and owned Stop also passed.
- [Android build](https://github.com/lly8666/wbd-next/actions/runs/50518084606) and
  [matching Linux ARM64 build](https://github.com/lly8666/wbd-next/actions/runs/50518084729)
  both come from that product. The ARM64 APK is independently APK v3 verified;
  the Linux archive is SHA256-verified and passed install, Ready, config/restart,
  Stop, reinstall and uninstall on a native ARM64 CI runner. Its Actions
  archive label retains an older suffix; the internal archive, receipt, source
  tree and hashes were verified for H3084.
- The Normal data-path result uses a matched server. No deployed service was
  changed. The AVD is not a real SIM or a Root Manager installation, and neither
  a production YouTube connection nor HTTP/3 was tested. This result does not
  attribute every cold-app incident to the corrected TCP ownership issue.
