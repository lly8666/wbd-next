# H3048: managed Android application DNS and separate IPv6 bootstrap

The actual handset reports H3047 source 82cdbfe83d643d59a9da635aee25fdaca13391fc.
Its last start reached the authenticated owner, IPv4 ordinary-app routing
and managed Tunnel DNS, and stopped normally. It contains no application
DNS reply, encrypted resolver behavior or HTTPS outcome. Earlier sessions
did not launch through the device's root manager. Private destinations,
resolver values, event times and certificate information are not retained.

Historical 1a681f159 enabled application TCP DNS and system UDP/TCP DNS
together by default. In that mode ordinary port 53 rules did not require
the selected Android NetID, and without an inner IPv6 gateway the relay
returned no AAAA and enabled IPv6 drop in its historical scope.
H3047 managed DNS matches the current Android user's ordinary UIDs and
selected Network NetID on IPv4 port 53; it returns real upstream AAAA
despite its IPv4-only inner TUN. Bootstrap server resolution is separate.

The task is authorized to restore the ordinary Android app DNS answer
behavior in the managed IPv4-only application policies while preserving
independent server-hostname AAAA, authenticated outer IPv6, and normal A
answers. Android system-follow, app encrypted DNS, private-DNS settings,
certificates, IPv6 literal/route behavior and other platforms are not
changed by this patch. Windows and Linux are checked separately under the
current supported routing scopes.

Only owned private authorities and TLS fixtures are used. A correct DNS
answer does not imply an HTTP/TLS connection, and an origin TCP reset
must not be conflated with what the App itself sees. No external
destination or real-device connectivity is inferred from the fixture.

The Android-specific DNS resolver opts in to local, empty NOERROR
answers for ordinary AAAA queries in the three managed policies.
A requests still go to the selected real upstream without rewriting.
Peer startup DNS remains separate as does system-follow mode.
This is an application DNS policy, not device-wide IPv6 egress control.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Restore IPv4-only ordinary app address filtering in managed DNS, without changing bootstrap or route ownership."}
```
