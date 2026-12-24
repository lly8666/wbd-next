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
