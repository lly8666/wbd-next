# H3078 Android APK DNS menu restoration

The exact signed 0.3077 payload retained the DNS rules and implementation
but missed `managed-dns-policy-v1` (present in 0.3076). The App therefore
showed system DNS as read-only and omitted the other three choices, because
it did not detect the bundled managed resolver.

The full cellular-native APK preset now includes the existing marker without
depending on a second workflow flag. The signed APK build reads it back.
0.3078 uses a distinct qualification identity and the exact 0.3077 Android
native bytes, including the managed DNS session-retirement candidate. The
Android route scope, DNS policy, IPv6 rules, FEC and establishment remain
unchanged. The system-VPN scope still intentionally uses system DNS only.
This is a packaging/UI fix, not an assertion of cellular app success.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Restore the existing managed DNS settings in the full Android APK preset and verify the signed marker that enables the original UI."}
```
