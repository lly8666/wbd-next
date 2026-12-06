# H2759 — correct H2758 Go overlay assembly lock

H2758 source b5f058d run47655559888 job146101035489 FAIL before original Go build: changed bridge overlay blob not synchronized in manifest. docs/evidence/M0/20261206-H2758-REAL-IP-DNS-BUILD-RESULT.json. Correct the exact result_blob to 3e9029975b9d28fd659b093d952fb60c2963668f; no product source change, no Rust/Windows/physical qualification inferred. Same native Windows build and tests; no additional matrix or Linux rebuild. Historical failures retained.

```feature-impact
{"kind":"updated","ids":["dns-split-ipv6"],"reason":"H2758 assembly lock failure recorded; H2759 corrects exact changed Go overlay blob, native qualification pending."}
```
