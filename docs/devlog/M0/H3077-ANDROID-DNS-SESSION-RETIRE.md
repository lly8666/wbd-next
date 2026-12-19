# H3077 Android managed DNS session retirement

Field input from H3076: all three recorded Cellular IPv4 outer sessions
(Off, Off, Fixed6) authenticated and reached native UID readiness; the
managed IPv4 resolver produced ordinary A replies. The report ends at
Fixed6 Stop and contains no later Off failure or app-attributed traffic.
It does not identify YouTube's resolver, socket, or data protocol.

In an owned Linux namespace, an established UDP/53 socket kept its old
IPv4 REDIRECT target after removing the rule and starting a new listener.
The retained socket received a refusal while a fresh socket worked.
Retiring just the old tuple made the same retained socket work
immediately without changing another DNS tuple or the new mapping.
[Controlled receipt run](https://github.com/lly8666/wbd-next/actions/runs/50476580720/job/155749242160).

This candidate withdraws the verified IPv4 managed UDP DNS REDIRECT
first, then retires only matching exact kernel entries for that former
private loopback listener, checked against destination NAT status and
the kernel connection ID. No system or app DNS cache flush, new resolver
policy, IPv6 changes, wire protocol, authentication, FEC, MTU or new
packet-path work. An unavailable kernel interface leaves existing Stop
behavior plus a typed local marker, with no broad fallback. Linux
isolated and stock Android qualification are separate from actual
Cellular/YouTube, which is not yet established.

[Production code Linux namespace check](https://github.com/lly8666/wbd-next/actions/runs/50477158716/job/155751027295)
on candidate `4ba04945f7b6f31a7c1d05a95ee7c90f24163c1e` passed exact tuple/filter tests and a real network namespace:
one old mapping retired, the held socket reached the new listener, and
the independent mapping remained usable. The Android qualification gate
also checks Android availability of the kernel operation separately
from tunnel establishment and normal business.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Retire only the former managed IPv4 UDP DNS listener’s known REDIRECT mappings at Stop; ordinary app routing, scope and existing DNS policy remain unchanged."}
```
