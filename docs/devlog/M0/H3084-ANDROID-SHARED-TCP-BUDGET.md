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
