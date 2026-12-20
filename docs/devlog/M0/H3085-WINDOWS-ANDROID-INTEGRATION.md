# H3085 Windows / Android isolated integration

- Branch: `experiment/m0-win-android-integration-h3085`.
- First parent (Android): `f3904278af9c568961d7172c3a5cecda75a90cab`, with the H3084 product at `c11a769810235f2b2908f7ac677d2d96c6ce3e2f`.
- Second parent (Windows): `5569e505a9eb04ed5ee30983661bbb6212491836`, the packaging-only tip for the prior product at `65406c860cd14f8272cf4a75540e86f5bb69ac41`.
- Verified common ancestor: `0553189ddd90cdbaa3247df671a9f75bf8879e06`. Both original branches and their complete development/evidence histories are retained.

Keep the Windows-only app-facing MSS alignment and the Linux/Android-only H3084 owner sizing refresh when resolving the shared owner conflict. The independent TCP flow edits merged together. Retain the active Android checkpoint and immutable [Windows cursor](H3085-WINDOWS-H3072-CURSOR.json) and [Android cursor](H3085-ANDROID-H3080-CURSOR.json) snapshots. The [H3084 Android tests](H3084-ANDROID-SHARED-TCP-BUDGET.md) and [H3072 Windows tests](H3072-WINDOWS-IPV6-MODE-MATRIX-PERFORMANCE.md) remain separate from the merged-source qualification.

Refresh the four stale Go overlay hashes in the strict Windows wiring manifest: admission_v4.go, linux.go, game_linux.go, and peer_linux.go. This preserves the exact-source assembly checks; the merge resolution does not edit any of those source files or change the original TLS/handshake code, FEC algorithms, or the IPv6 boundaries.

Build Windows x64, Android arm64/amd64 and Linux ARM64/x64 peer from the same integrated source. Re-test real Windows browser upload and Android 16 ordinary-App Fixed6 warm-switch TCP, Game2/4 FEC Off, and IPv6 outer-carrier separation. Physical phone, mobile YouTube, and production deployment are outside this CI qualification.

```feature-impact
{"kind":"updated","ids":["windows-native-transport"],"reason":"Integrate the previously qualified Windows native path with the Android experimental source and require fresh shared-source tests."}
```
