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

## Measured integrated qualification

All product builds use `0dcc8b0b4e0957bff367bed831cd64d398d15d7a`. The initial Android harness run stopped before opening a session because its branch check still named the donor branch. The scope-only harness update moved no product bytes and replayed the same artifacts.

- [Android mode replay](https://github.com/lly8666/wbd-next/actions/runs/50573535563) and [IPv6 outer-carrier/privacy replay](https://github.com/lly8666/wbd-next/actions/runs/50573535551): four stock Android 16 cases passed. Same-installation Off → Off → Fixed6 → Off delivered the full 6,553-byte TCP response and EOF; the reused server owner moved its new-flow budget from 1279 to 1265 and back to 1279. Game2 and Game4 FEC Off passed both cold and same-installation mode changes. The hot case observed 5 service epoch reservation retries before success; admission policy was not modified. The IPv6 outer case retained the ordinary-App IPv6 egress boundary and IPv4 TCP/UDP business and restored owned routes on Stop.
- [Windows actual Edge/WSL upload](https://github.com/lly8666/wbd-next/actions/runs/50573595490): same-source Normal Fixed6 native TCP, UDP and owned Stop passed. Real Edge uploaded verified 4 MiB bodies at 44.97, 7.85, 8.08 and 15.58 Mbit/s on clean, 400 ms delay-only, and two GE20 draws respectively; serial and four-concurrent requests also matched their expected bytes and hashes. This is a functional retest and fresh measurement, **not** a paired performance comparison against the old Windows binary.
- [Windows x64 / Linux ARM64 build and package](https://github.com/lly8666/wbd-next/actions/runs/50572954466) and [Android ARM64/x64 / Linux x64 test peer build](https://github.com/lly8666/wbd-next/actions/runs/50572954662) passed. The portable Windows GUI completed 452 checks; official shipped runtime signing checks passed. Linux ARM64 install, Ready, config/restart, Stop, reinstall and uninstall passed on its native hosted runner. Physical Windows NICs, Root Manager on a real Android phone, mobile YouTube, and production deployment were not tested.

Both input branches' development logs and evidence files were compared against the published merged tree. All 4,974 Windows-side and 5,025 Android-side files in the two evidence/development directories retained their exact bytes (counts overlap). Both archived cursor snapshots match the original blobs. The 157-entry Go source wiring check matched the published merge.
