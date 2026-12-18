# H3047: Android Root managed DNS upstream review

Base A1 product a1b26c5d4756eb08c4e94d60cb119ce514f7f142, Android
experiment H3046 495fd06ac3ebb7ea5aebeca7e899be3118721d08.
A physical report showed active, later removed managed Tunnel DNS
across IPv4 Normal Fixed all-ordinary-app sessions. It did not capture
chosen upstream, DNS requests, responses, answer type or return code.
No private destination, resolver, setting values or report is reproduced
in repository artifacts. All DNS authorities and content for tests are
owned, isolated and generated.

A1 native reproduces two gaps using a local controlled authority: the
query forwards a client EDNS UDP response size without accounting for the
actual TUN payload, and an unanswered UDP exchange can consume the entire
attempt without trying TCP on the already selected endpoint. Fix only the
managed tunneled upstream leg. Limit the offered UDP size to the
authenticated IPv4 TUN budget, preserve EDNS flags/options, and try TCP
on the same authorized resolver and route if UDP times out or valid TC
requires it. Do not change association checks or replace negative or
refusal replies with another resolver. Keep the app-side TC behavior
for answers bigger than the original application's UDP allowance.

A separate Android settings issue reset inactive custom DNS fields when
saving a different mode. Preserve validated dormant values, without
activating any inactive policy. The scope is ordinary IPv4 UDP/TCP53 for
the selected Android user; Android Private DNS, app-encrypted DNS and
peer-hostname bootstrap remain separate. This does not establish the
specific cause of any real website failing to open.

Native/stock build and guarded authority matrix are separate from
physical ARM64 and existing Root Manager authorization. The independent
H3047 package must coexist with previously delivered 0.3045 and
0.3046, never inherit any grants, and may use only the normal already
authorized root interface. No outer transport, authentication or
server deployment changes.

## Owned acceptance

Product 82cdbfe83d643d59a9da635aee25fdaca13391fc built Android x86_64,
Android ARM64 and the matching Linux x86_64 peer. The older Ethernet
job on the same build remained blocked at the stock guest's DHCP lease, before
the product launched; this is distinct from the scoped stock Wi-Fi tests.

Six stock Android 36/Linux L4 tests passed across three original workflows:
50208667851 (Tunnel Off and Fixed6), 50209059499 (manual Direct),
50209627873 (System, Domain Split and Tunnel Auto). Earlier pending or
failed fixture states are kept separately. On Tunnel, App EDNS4096
was announced as 1232 to the actual chosen IPv4 UDP upstream in the
authenticated TUN. The synthetic no-response cases used same-endpoint
TCP; valid negative replies were returned unchanged. Physical-only
and System did not gain this silent-UDP retry. Bootstrap and excluded
ordinary UID used their selected physical DNS. Domain split hit both
approved egresses; wrong-authority count was zero. HTTP after resolution,
numeric TCP/UDP, and owned Stop were verified.

Independent exact signed x86_64 GUI 50209745579 verified the actual
launcher, switching all DNS modes, both manual addresses across Save
and process restart, separate server bootstrap field, and 0.3045
co-install with two AppIDs. No root approval or connection was invoked
by that GUI test; the separate data runs own those observations.

The same-source, signed ARM64 candidate has an independent AppID, not a
replacement for existing installs. Handset manager approval remains
with its user. The user's report distinguishes a subset of destinations
from blanket DNS outage, but includes neither records nor DNS error
classes. No public domain or actual user upstream was contacted.
A dormant direct-mode follow-selected-network checkbox is a separate UI
persistence limitation; manual address values were the change here.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Preserve dormant custom DNS settings and make managed IPv4 tunneled DNS use a bounded UDP offer and a same-resolver TCP retry, with independent stock and physical qualifications."}
```
