# H3037 · Restore the actual Android root application on current M0

- Shared base `0553189ddd90cdbaa3247df671a9f75bf8879e06` (H3036).
  Historical Android `1a681f159fbd6eb2bccb9502c76ba415a4ea3aa2`,
  merge-base `6b8617626648a6ebed6ecad3e3be63016a3249bb`.
- User explicitly narrowed the experiment to the historical root edition.
  Separate branch `experiment/m0-android-root-port`. Ordinary Android
  VpnService development was stopped and is not included. No main merge,
  production deployment, privilege acquisition, old provisioning scripts
  or altered outer protocol.
- The prior functional APK was `android/root-app`, not the other Android
  directory. Preserve B113/B114/B124d product UI, local settings, selected
  network, normal manager interface, credential owner and exact Stop where
  applicable. Old device evidence stays on the old version. This import is a
  file whitelist, not an old tree/workflow merge.
- New Android controls use current M0 IPv4/IPv6 and independent SNI, exact
  Normal/Game/FEC mapping, `dns.direct`, and authenticated QoS settings.
  The build path separates UI-only stock checks from exact-source Bionic
  core supply and device business tests. No root request is needed for the
  UI-only menu, and a stock userdebug shell is not a physical root manager.
- Initial qualification deliberately checks the Android launcher and actual
  stock host TAP/guest link separately from M0 business. Record real job
  names, source, logs and any holes. Release and physical receipts remain
  unqualified.

## H3037 receipts so far

- Local source `e56a554da65bc2d5799fa9c3c67ba0c957e3096e`: real stock
  AOSP Android 15 (API 35) x86_64, normal UID 2000, debug signature verified,
  actual launcher pages and immutable Save/reopen of one synthetic IPv6
  profile after process stop. Neither Connect nor root setup was invoked.
- Early workflow 50026816052 rejected the runner context before any job.
  Hosted UI runs 50027042982 / 50027123750 / 50027266307 did not reach guest
  testing because the official AVD executable needed libpulse0 on the host.
  Corrected hosted UI 50027854602 and business 50027854988 used same source
  `e2dc71e85ec4b7bcb5528b250c74e8aac1a7669a`. Its native jobs failed target
  provisioning before native compile; do not count them as tested business.
- Preserve old intercepted DNS controls and saved config data, but new setup
  visibly defaults to ordinary Android DNS. Explicit legacy interception
  is not silently degraded. App config persistence and scoped approved
  rooted business are separate qualification surfaces.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Add the previously working Android root SKU to the current M0 experiment with scoped Android Network and UID routing, exact ABI packaging, and clear split between verified UI and pending native business."}
```
