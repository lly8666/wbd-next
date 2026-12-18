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

## Evidence

Exact 0.3048 Android and Linux L4 source 1f5e42d0c5f33cb538ebc3d360845e289b561db8.
Four stock Android 36 arms observed selected UDP/TCP AAAA locally empty in
all three managed modes (zero such upstream queries), ordinary A and
business/TLS controls intact, and genuine AAAA retained by stock System
mode and an excluded UID. 50213689038 independently used the exact
configured IPv6 resolver, AAAA-only private server, authenticated IPv6
outer and ordinary IPv4 business and Stop. It is not a test of a
handset or of blank GUI Platform DNS. First API image provisioning
failure was before product execution.

H3047 Off and Fixed6 each distinguished an exact tunnel DNS A answer
and authentic IPv4 application route from successful HTTPS, a hostname-
mismatched rejection, and an actual connection reset. These passed
within a workflow whose independent stock IPv6 application witness
reported no AOSP resolver AAAA on wire and was inconclusive.
The original report cannot classify any real website from these results.

Linux native 0553189ddd90cdbaa3247df671a9f75bf8879e06 had direct ordinary
IPv6 TCP and UDP on the private physical WAN before, while authenticated
outer IPv6 and authenticated inner IPv4 were serving, and after Stop,
with matching independent payload hashes and source. The known IPv4
TUN still did not own an IPv6 route. The Windows measurement uses the
same product and W1Q stock Normal/all. A harness-only retry 50214335015
verified IPv6 TCP SYN and UDP source ports at the independent physical
edge, matching nonce hashes, concurrently valid protected IPv4 and
owned Stop. Initial incomplete collector parsing remains in the evidence
record. Neither test infers physical/public Windows or Linux DNS
selection behavior. No desktop product change.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Restore IPv4-only ordinary app address filtering in managed DNS, without changing bootstrap or route ownership."}
```
