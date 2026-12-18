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

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Preserve dormant custom DNS settings and make managed IPv4 tunneled DNS use a bounded UDP offer and a same-resolver TCP retry, with independent stock and physical qualifications."}
```
