# M0 H3049 — Android protected application IPv6 egress

- Branch: `experiment/m0-android-root-port`, prior H3048 exact product `1f5e42d0c5f33cb538ebc3d360845e289b561db8`, cursor `3009942800ef72466bbc1c9b9c37e1685bd8a770`.
- The handset had authenticated startup and controlled IPv4 application routing. H3048 suppressed selected ordinary application's AAAA in managed DNS but offered no data-plane protection for cached or literal IPv6. Its DNS behavior cannot diagnose an externally reported browser reset, certificate error or resolver reply.
- Acceptance: use trusted private targets to show selected UID's literal TCP and UDP IPv6 works before and after Stop and cannot reach that destination while protected; unselected/explicitly excluded app remains unaffected; authorized IPv6 server startup and protected IPv4 TCP/UDP continue, with an IPv4 server control. IPv6 loopback and server control-plane remain outside the protected application egress guard. Keep the existing DNS policies, peer validation, protocol, and private trust settings.
- Runtime evidence is recorded separately from build/package checks. Stock Android fixture and ARM64 artifact are not physical handset coverage. Do not infer public sites or unaffected apps are protected.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Android scoped IPv6 application egress only; peer startup and desktop products are unchanged."}
```

## Build identity

- Initial frozen source 91511466f9c2ab018998c7544da073d321d8f3ef: Actions 50216205181 compiled the native Android payload both architectures. Independent APK badge verification rejected a mis-selected H3048 identity on both; no candidate was delivered.
- Rebuild 50216547689 at 2dd5e59ccc614d806fae37beeef389be3173ab06 changes only one packaging selector, to independently installable H3049. IPv6 protection and DNS product source are otherwise unchanged.

## Controlled acceptance

- Run 50217079920, fixture 60125a8bcf06ee9294ff1cd6c08b9e9588e8875c: outer4, outer6 and managed-a-https passed; exact product 2dd5e59ccc614d806fae37beeef389be3173ab06.
- Both outer families carried ordinary IPv4 TCP hashes/EOF and four UDP datagrams. Active protected IPv6 TCP/UDP were denied and zero packets reached the private origin; exclusion and Stop controls received real payloads. Exact server hostname AAAA selected real outer IPv6; cleanup removed all owned IPv6 rows.
- Controlled custom IPv4 A and CNAME answered on the verified tunnel endpoint, with same-endpoint TCP retry. Trusted HTTPS passed; wrong hostname and deliberate reset stayed distinguishable even after correct A. This is not evidence about the handset or other services.
- Official signed ARM64 archive 17192016124; selected test packages coexist via a new package ID, not by changing the prior install.

## Prior card row retained (H3048)

```json
{
  "platform": "Stock Android 36 / exact Linux L4",
  "scope": "H3048 managed AAAA empty; System/excluded unchanged, A and data/Stop intact. Explicit AAAA server startup authenticates IPv6 outer.",
  "status": "FUNCTIONAL_PASS",
  "source_sha": "1f5e42d0c5f33cb538ebc3d360845e289b561db8",
  "evidence": "docs/evidence/M0/20261218-H3048-ANDROID-AAAA-BOOTSTRAP-AND-DESKTOP-IPV6.json"
}
```
