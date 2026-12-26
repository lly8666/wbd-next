# H3285 final delivery result

Selected product SOURCE `00a5f5657fc7eb97d7eecd18dd44d6636963852b`, tree a7574040e2cb5c07848577defceafd97908bc333; fast-forward central experimental branch from 23b2da559b72cb0e5fc36a3374edb0bccaf786c1, no main promotion. Product code is the exact selected Android-tested RAW recovery ce62 and Windows-tested corrected 628 target code as described in [native qualification](H3285-FINAL-RAW-STALL-HEALTH-QUALIFICATION.md). This final report changes docs only.

## Three exact-source release packages

[Build 51948715917](https://github.com/lly8666/wbd-next/actions/runs/51948715917) **3/3 success**, all production no-probe builds. Independent downloaded archive manifests, SHA, target ABI validated:

| Product | Bytes | SHA256 | Action artifact |
|---|---:|---|---|
| WBD-Windows-x64-H3285-00a5f565.zip | 13555364 | d20c0307cbb069504b2411649aa7fe31705c1215ae159524d57132a796302167 | 17912676420 |
| WBD-Root-0.3285-arm64-00a5f565.apk | 9623275 | 2e68f29f9011c746f6ef7c0fa3c83397216109e01023d31c6a9e506b0fd7b70f | 17912236789 |
| wbd-next-H3285-linux-arm64-server-00a5f5657fc7.tar.gz | 8193342 | 4ab6d1b3bd90e9bf417ede0055153bd2b0fe15061607f7215cdf8be7cca3b4dc | 17911943410 |

- Windows: actual final ZIP DLL LoadLibrary/GetProcAddress **95/95** complete production symbols, 104 engineering exports, 0 test exports; GUI468, PE x64, official Wintun/SYS/CAT signatures valid. Product exe/dll unsigned and xdpapi signature check reported UnknownError, not asserted signed. Original C++ fault oracle, four no-probe ABI tests passed. Windows target product changes absent after 62824589; actual Fixed6/Game4 Win qualification refers to same target code at 628. No physical user NIC claim.
- Android: actual APK ARM64 ELF, signed alignment and native asset source/hash/source feature manifest. Qualification signing key freshly generated, **not same as H3280**; backup config, stop/uninstall old before installing if signature mismatch. API36 AVD x64 actual recovery separate; no actual ARM-phone device qualification.
- ARM64: actual AArch64 ELF64/glibc2.31, no probe features/exports, old runtime overrides unset, actual native install/ALL_CLI/Ready/Stop/reinstall/uninstall. Two specified targeted host Rust tests each actually executed and passed (h3285_raw_stall_requires_real_observations_same_high_queue_and_time; h3285_raw_recovery_is_bounded_and_never_retries_old_receipts).

## Final source ARM L4 representative real transport

[51949577441](https://github.com/lly8666/wbd-next/actions/runs/51949577441), artifact 17911824926 digest SHA256 90d684812aef8ad368a668e9cdd033c1ed4ac6fee612d735c7083b29bc440e54, exact final peer artifact17912591746. Actual full 110s Normal Fixed6 clean bidirectional client+server L4: UP292.68 / DOWN453.50 Mbps, 8/8 TCP exact hash/EOF, 110/110 seconds each direction progress; UDP143220/143220 in each direction zero loss, p99 .957/1.724ms, ping220/220 p99 2.42ms, short24/24 ≤2s and post-load8/8, server/client1.313/1.465 cores. Both actual Health copies7 and peer authenticated receive7, Stop0, no RAW stall/recovery or false retire. Original Action red **only** ancillary newly added server Fixed6 marker regex looked for wrong log name, offline actual raw artifact confirms client V4_PUBLIC_FEC2_READBACK profile6 requested=applied=1 pending=false; server V4_PUBLIC_MULTI_NATIVE_FEC_EFFECTIVE same profile and per-lease authenticated READY. Source/repair copied counters client 5,542,229/6,927,987; server6,014,786/7,519,370; actual M4 not_proven=0 both. Original CI red preserved, no repeat or changed threshold. Actual product L4 regression qualified.

## Scope and limits

The user's Android Normal prolonged RAW uplink stall is demonstrably an existing old-source issue; same AVD old generation actually reproduced peer health90. Selected bounded RAW same-scope reopen verified once Off and twice Fixed6 with genuine fresh FD copy and independent inode change, no enlarged sndbuf or replay. Fixed6 strict tail UDP/Ping qualification remains FAIL at actual second recovery window, despite full TCP EOF and immediate resumed traffic. Kernel queue retention itself not eliminated; each generation maximum three recovery attempts and 10s spacing. Game RAW witnesses only, no automatic lane FD swap selected; production Linux L4 and Windows WinXDP do not share RAW FD recovery. No physical Android ARM device, physical user WAN, or unlimited hour-scale no-failure claim. Service RX kernel cap observation separate, no sysctl or SO_RCVBUFFORCE modification in this release.

```feature-impact
{"kind":"none","ids":[],"reason":"Delivery and actual final-source evidence only; no product/config/default change."}
```
