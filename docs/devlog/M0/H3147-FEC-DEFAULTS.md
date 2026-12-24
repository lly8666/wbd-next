# H3147 – graded local FEC admission and 896 receive groups

Baseline: H3146 evidence tip c79374671f8942efdd65d2f054e979ca385ed7d4.
User requested enabling the graded admission and 896-group receive window by default on all shipped FEC modes and platforms.

- Normal Fixed and Auto use the existing two-flight P2 pipeline; when both flights remain unfinished, queued original repairs for 1, 2–3, or 4+ closed groups reduce the next fresh-source allowance by 1, 2, or 3. Spare original send credit can service planned repair rows. On Auto, the same rule follows the current profile. Windows uses its existing mixed-loan settling and now includes the tail-slot fill.
- Game2/4 Fixed uses the same pressure tiers with its own actual two-flight pending/credit state and bounded ready-source allowance, without adding a lane, timer, or new queue. Off has no FEC admission rule. No new Game Auto mode.
- Common receiver count limit becomes 896; 48 MiB byte budget, 150 ms age, 1024 ID reorder bound and delivery identity rules are unchanged.
- Fixed redundancy profiles, repair age (Normal 10ms / Game 5ms), session handshake, authentication, validation, wire formats and default Off/FEC choice unchanged. Historical Linux Normal comparisons may explicitly request the old 640 and Original P2 policies; no legacy policy selected by default.
- Android version 0.3147, same package, min SDK and original signing path.
- Local native component regression: 86 passed, one pre-existing ignored. All seven Normal and Game profile choices, Auto revision, separate 640/896 receive-cache behavior, pressure advance/settle and recovery. Windows MSVC build and real cross-platform runtime validation must be confirmed independently.
- Release workflow uses one exact source for Windows x64 portable GUI, Linux ARM64 server, Linux x64 peer, signed Android x86_64/ARM64. Planned isolated checks include Linux ARM64 mixed modes, Windows native normal/fixed/auto/Game2/4 off/fixed, API36 Android native and APK switch, representative paired-erasure 400/500 ms Normal. Results must be read from completed jobs, not this plan. No physical handset, production server, or user host was changed.

- First release attempt 51516580800 failed in existing Linux 11-versus-13 source-lock count assertions and APK version-gated license/host tests. Updated both explicit counts to 13 (6 replacements, 7 creations), retained every independent Git blob hash, and included 3147 in all four original APK version guards. No product FEC behavior changed in the retry.

- Second release attempt 51517045063 passed both signed Android builds. Linux legacy bundle recipe omitted the two existing, manifest-pinned H3129 lease source replacements; reused exact Android assembly plan for those files. First Windows real MSVC engine build passed but old package call omitted the optional integrated Uplink build; restored H3112/H3119 integrated package path and self-tests. No changes to application or protocol semantics.

- Third release run 51517839935 produced exact Linux x64/ARM64 binaries and signed Android builds. ARM64 native install/systemd smoke passed; three peers reached Ready, but historical mixed test lacked its output directory and exited before UDP. Corrected that harness only; rerun explicitly consumes immutable product 62dc741bd9e62e7205d374c563356237a35f1011 from the third run. Auto with profile 0 is valid and is not claimed to have exercised positive-profile repair admission.

## Final evidence, 2026-12-24 UTC

**All three delivery binaries use the frozen product source
`62dc741bd9e62e7205d374c563356237a35f1011`** (tree
`07b68b4a578547d97afd26fc1c8525b56ff74a58`). Subsequent source changes
are only verification workflows, test harnesses, and this log. Exact
product inputs are checked before accepting replayed artifacts.

### Source and component checks

- Local native Rust 86 passed (one historical ignored); 14 existing
  canonical assembly checks also passed. The fixed and Game tests exercise
  all seven grades; Auto revision test preserves the common policy; the
  640/896 receive-window comparison exercises real late-row recovery and
  the unchanged byte/age/reorder limits.
- Both Linux native ISAs compiled with source-locked Go and ISA-L; real
  Windows MSVC compilation and its native component suite passed. The
  release package uses the original WinGUI and integrated Uplink tools.
- Android signed AMD64 and ARM64 payloads, SDK 28 minimum, ISA-L native
  license and bytes, and host-side application checks passed.

### Runtime matrix

| Exact product | Evidence |
| --- | --- |
| Windows x64 full portable ZIP -> actual same-source WSL2 Linux server | [51519566184](https://github.com/lly8666/wbd-next/actions/runs/51519566184), 7/7: Normal Off, Fixed6, Auto, Game2 Off, Game2 Fixed6, Game4 Off, Game4 Fixed6. Actual business and owned Stop, no Npcap. Both positive-FEC endpoint default markers checked. Previous run used stale fixture missing the explicit server lease and exited before client Ready; this was corrected by the existing H2881 verified-lease fixture, not by changing the product. |
| Native Linux ARM64 | [51518702306](https://github.com/lly8666/wbd-next/actions/runs/51518702306), 3/3 jobs: actual installed systemd Ready/config/restart/Stop/reinstall/uninstall, mixed three-client 48 exact UDP echoes and independent Stop. Auto profile5 (applied=1 both roles), Game4 Fixed6 and Game2 Off; default markers verified for positive modes. |
| ARM64 sustained four-flow synthetic paired-erasure cases | Same run, 8/8 sessions verified body, both endpoints reported 896 and default graded policy, cleanup complete. 400ms Fixed4 335.69–361.99 Mbps; 500ms Fixed6 465.07–485.27 Mbps. Forward 20% paired loss, reverse 5% iid and 20% paired, two repeats each. Different VM runners: not an A/B comparison or field speed promise. |
| Android API36 actual signed APK (x86_64 AVD) | [51517839935](https://github.com/lly8666/wbd-next/actions/runs/51517839935), actual app Off -> stop/reconnect Off -> Fixed6 with real UDP 47/1200/1232, exact TCP body and DNS, Fixed6 applied=true, clean Stop. Same-source approved native component bytes. |
| Android API36 native ordinary App business | Game2 Off/Fixed1 in 51517839935; Game4 Off/Fixed1 and Normal Auto (positive profile5 and both defaults verified) in [51519919032](https://github.com/lly8666/wbd-next/actions/runs/51519919032), the Auto attempt was rerun once after an ADB-root transport failure before product startup. Game4 first attempt lost the test window foreground; fresh emulator passed the original requirement. |
| Android independent Fixed1 short CLI final readback | **Not a full qualification PASS.** Two attempts had actual FEC traffic and verified 896/graded on both ends (second client received 140/140 sources and 45/45 repairs; server applied revision1), but the client short-session readback remained requested=1, applied=0, pending=true. Strict fixture rejected this. Actual APK Fixed6 above passed, no change made to conceal Fixed1 result. |

Actual Game clean-path validation does not establish Game weak-link
throughput improvement or activate every pressure tier; those tiers are
covered by the controlled component tests. No physical Android handset,
cellular carrier, real Windows AX200, live production server or
full cross-ABI device/OS-version performance acceptance was performed.

### Delivery provenance

| Artifact | Size | SHA256 |
| --- | ---: | --- |
| [WBD-Windows-x64-H3147.zip](https://github.com/lly8666/wbd-next/actions/runs/51517839935/artifacts/17739774003) | 13531423 | `539004f6b000a1d7d3e897bf4abd129a6e0d5c38edc6b2a618d4713b715776bf` |
| [WBD-Linux-ARM64-H3147-server.tar.gz](https://github.com/lly8666/wbd-next/actions/runs/51518702306/artifacts/17740098269) | 7976117 | `5d7e192b32c4bfce127c8be4dfebbcd87b5d44caa68110268d45ed809b05b854` |
| [WBD-Root-0.3147-arm64.apk](https://github.com/lly8666/wbd-next/actions/runs/51517839935/artifacts/17741175185) | 9373419 | `8569c774b8c0470aa9477106fec47509ab9caef78cfa32b484d52e4c1bffc11a` |

Independently checked artifact ZIP digests, inner file SHA256 manifests
and PE/ELF architecture. Windows GUI self-test 468 checks; WBD binaries
unsigned; official Wintun and XDP driver catalog and SYS signatures
Valid; stock xdpapi.dll has a Microsoft certificate but Authenticode
status UnknownError, not claimed Valid. ARM glibc build baseline 2.31
(server 2.17 maximum symbol, Rust 2.29), archive is hash verified, no
product code signature. Android `org.wbdnext.rootclient.h3125rxaux`,
versionCode3147, v3 qualification signature verified; certificate
`b476418083897d4d091941b94f54fb9e38d68783fd3b56938111de79d8700243`.
The existing build creates a fresh qualification key per invocation;
same package is not a guaranteed same-certificate upgrade. Retain/export
settings before manually reinstalling if Android rejects an update.
No new production signature or re-signing was introduced.
