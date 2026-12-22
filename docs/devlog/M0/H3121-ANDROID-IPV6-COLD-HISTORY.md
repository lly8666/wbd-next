# H3121 | Keep recent Android IPv6 cold attempts together

The supplied 0.3120 field export records an authenticated Wi-Fi session with
confirmed DNS/app policy withdrawal. Two cellular starts did not establish.
The first shows inbound frames accepted by the local destination filter and
rejected by parsing. The last shows 15 selected-interface outgoing SYN copies,
no exact reply, and no tap drop. Its detailed samples displaced the earlier
start in the TXT. A kernel copy is not radio or server evidence. A locally
filtered packet or header with SYN-ACK bits is not proof of a server reply.

This diagnostic-only Android build retains up to three previous observable
IPv6 starts and one current start within the existing bounded receipt files,
each with up to eight cold samples. It groups by the actual start and records
the physical network class, receive link framing and highest observed stage.
Only the existing packet parser's rejections add counters. Each reject field
is all local-filtered rejects / header tuples matching the configured flow
in the reverse direction. The final SYN-ACK field is only a count of rejected
headers with those flags. It does not validate those headers or the sender.
No packet contents, addresses, keys, credentials or sequence numbers; no
probes, protocol, validation, routing, DNS policy or product default changes.
The signed diagnostic package can be installed alongside the regular client.

Recommended field run: stop the existing app; install the diagnostic package,
import the same configuration and approve Root normally. On cellular, connect
once, wait about 15 seconds on failure, stop and export Settings → Diagnostics
and recovery → Export diagnostic. Do not repeat Wi-Fi or alter a network policy.
Existing owned-server ingress counters can be consulted separately if available.

```feature-impact
{"kind":"none","ids":[],"reason":"Retain bounded diagnostic-stage evidence and classify existing IPv6 receive rejections without changing network behavior."}
```
