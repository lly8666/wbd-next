# Exact preceding feature card

```json
{
  "schema_version": 1,
  "id": "fec-fixed",
  "name": "Normal 固定FEC2",
  "summary": "P2 retained. H2743 long-gap regression PASS; H2744 grade contrast exact 4/4, no Strong joint gain. H2746 12/12 native product download exact; bare reference failed. H2747 serial owner CPU sampling NOT_RUN.",
  "owner": "M0/M3 + FEC实验",
  "stage": "experimental",
  "development_branch": "experiment/fec-network-tuning",
  "available_on": [
    "integration/w168-freeze-windows-adapter-20261026",
    "main",
    "experiment/windows-wiring-arm64-native-parallel-20261028"
  ],
  "defaults": {
    "mode": "fec-fixed",
    "--fec-profile": "1（可选0..6）",
    "production": "FEC OFF"
  },
  "usage": {
    "cli": "Windows isolated candidate --native-v4-product --lanes 1 --fec-mode fixed --fec-parity 4 --fec.mode fixed --fec.profile light|mild|medium|balanced|high|strong|maximum; original carrier fixed4 separate from Rust FEC2 selection. Fixed profile6 native two-OS functional PASS at precise source4977f; other profiles and real WinForms remain unverified.",
    "config": "Existing Windows original Rust Fixed readback H723 now exposes actual installed profile/revision independently from optional Quality maturity; new SOURCE native proof pending. Legacy Go carrier fixed4 is not FEC2 profile6 and GUI actual Applied remains NOT_RUN.",
    "gui": "Windows真实WinForms Applied/Disconnect仍NOT_RUN，不从CLI或M2组件PASS推断"
  },
  "code_refs": [
    "r0/go_overlay/internal/v4productcli/linux.go",
    "r0/go_overlay/internal/realityfront/fec_v2_policy.go",
    "crates/wbd-engine/src/v4_fixed_stream.rs",
    "crates/wbd-codec/src/fec_v2.rs",
    "r0/go_overlay/cmd/wbd-client/m0_windows_v4_mode_selection.go",
    "r0/go_overlay/cmd/wbd-client/m0_native_v4_windows.go",
    "r0/go_overlay/internal/realityfront/bridge_v4_windows_fixed_stream.go",
    "crates/wbd-engine/src/v4_windows_owner.rs",
    "r0/go_overlay/internal/runtimeentry/r0_fec2_product_adapter.go",
    "r0/go_overlay/cmd/wbd-client/m0_native_v4_peer_windows.go",
    "crates/wbd-engine/src/v4_windows_fec2_owner.rs"
  ],
  "doc_refs": [
    "docs/architecture/FEC_V2_BALANCED.md",
    "docs/evidence/M0/PLAN019-one-exact-binary-source-Fixed-Auto-Game2-Game4-20261020.json",
    "docs/evidence/M0/PLAN026-WINDOWS-FIXED-MATURE-SOURCE4C6-20261029.json",
    "docs/devlog/M0/20261101-PLAN027-H720-FIXED50-PASS-NEXT-C100.md",
    "docs/devlog/M0/20261101-PLAN027-H723-WINDOWS-FIXED-ACTUAL-INSTALLED-READBACK.md",
    "docs/devlog/M0/20261202-M0-H2693-FEC-RETIRED-SYSTEMATIC.md",
    "docs/devlog/M0/20261202-M0-H2694-FEC-RX-FIXED-SYMBOL-SLOTS.md",
    "docs/devlog/M0/20261205-H2737-FEATURE-CARD-HISTORY.md",
    "docs/evidence/M0/20261205-H2737-WINDOWS-P2-SLOT-TUNE-RESULT.json",
    "docs/devlog/M0/20261205-M0-H2738-WINDOWS-FEC-DIRECT-SOURCE.md",
    "docs/evidence/M0/20261205-H2738-WINDOWS-FEC-DIRECT-SOURCE-RESULT.json",
    "docs/devlog/M0/20261205-M0-H2739-WINDOWS-FEC-M1-BATCH.md",
    "docs/evidence/M0/20261205-H2739-WINDOWS-FEC-M1-BATCH-RESULT.json",
    "docs/devlog/M0/20261205-M0-H2740-WINDOWS-P2-SATURATION.md",
    "docs/devlog/M0/20261205-M0-H2741-WINDOWS-TUNNEL-DATAGRAM-DELIVERY.md",
    "docs/evidence/M0/20261205-H2740-WINDOWS-P2-SATURATION-RESULT.json",
    "docs/evidence/M0/20261205-H2741-WINDOWS-DATAGRAM-AND-SATURATION-RESULT.json",
    "docs/devlog/M0/20261205-M0-H2743-WINDOWS-AUTHENTICATED-GAP-RECOVERY.md",
    "docs/evidence/M0/20261205-H2743-WINDOWS-GAP-RECOVERY-RESULT.json",
    "docs/devlog/M0/20261205-M0-H2744-P2-SATURATION-GRADE-VALUE.md",
    "docs/evidence/M0/20261205-H2744-P2-SATURATION-GRADE-RESULT.json",
    "docs/devlog/M0/20261206-M0-H2745-DOWNLINK-CAPACITY-SEPARATION.md",
    "docs/evidence/M0/20261206-H2746-NATIVE-DOWNLINK-CAPACITY-RESULT.json",
    "docs/devlog/M0/20261206-M0-H2747-DOWNLINK-SERIAL-OWNER-PROFILE.md"
  ],
  "verification": [
    {
      "platform": "linux/amd64",
      "scope": "原Go TLS与Rust真实raw/TUN：Fixed原生初始Applied、64 UDP/Stop特定组合（旧L源码，非本次审阅SHA）",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "c81838f10371d9ecb6a88fd3cabb8692fd8fff85",
      "evidence": "docs/evidence/M0/PLAN019-one-exact-binary-source-Fixed-Auto-Game2-Game4-20261020.json"
    },
    {
      "platform": "linux/arm64 + linux/amd64",
      "scope": "F实验分支W168：Fixed6 20秒UDP配置/场景观测，仅观察/特定case通过，非全平台质量门",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "0776fc4ede72fabd711e8333568eb88a58e8a6ea",
      "evidence": "docs/evidence/fec-network-work/20261026-W168-56case-UDP-ARM64-AMD64-Matrix-Completed.json"
    },
    {
      "platform": "windows/x64",
      "scope": "Fixed6 original Go TLS feature7 native cross-OS positive attempt: admitted genuine guest NPF route but Windows original M2 reverse-kind1 feedback draft refused before product READY; Normal/off and Rust module-only PASS do NOT count as Fixed6",
      "status": "FAIL",
      "source_sha": "19db3a812c50a87d2c70618d18314a919cf831cb",
      "evidence": "docs/devlog/M0/PLAN024-W168-Fixed6-resumed-Linux-wide-reuse-intent-20261027.md"
    },
    {
      "platform": "windows/x64",
      "scope": "undefined；候选源 8e0daba5，不是Linux或Normal的通过",
      "status": "FAIL",
      "source_sha": "8e0daba50b793b4b38d64ccb094f9547a96374b5",
      "evidence": "docs/devlog/M0/PLAN024-W168-Windows-whole-product-wiring-recovered-20261027.md"
    },
    {
      "platform": "windows/x64 signed Npcap Wintun ↔ linux/amd64 WSL2 true kernel",
      "scope": "Main S61 exact true native fixed mode real UDP/TCP both directions and Stop; original original-Go TLS Rust FEC2, no loss recovery throughput claim",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "33ed20b4717dac23a2d70c02da170a57daeb02e1",
      "evidence": "docs/evidence/M0/PLAN025-H309-main-S61-33ed-seven-modes-20261028.json"
    },
    {
      "platform": "linux/arm64 original-Go TLS Rust native raw/TUN 2 netns under authentic tc netem",
      "scope": "FEC6 150Mbps surviving-egress netem 30% IID/200ms each way, original Go TLS Rust full 60s 50Mbps logical offered/direction, actual 49.648/49.650Mbps, residual0.0323/0.0347%, genuine 16:20 native FEC6 Applied on both sides and >112k recovered source each side, Stop PASS; original no-damage preauth failure Actions40613090176 still FAIL, CPU PSI up and M2 repair0; physical preloss wire cap/mixed/TCP/oneway NOT_RUN.",
      "status": "PERFORMANCE_PASS",
      "source_sha": "f7ee097e116ab813f9ba23514df01a3f0f9d342a",
      "evidence": "docs/evidence/M0/PLAN025-H313-ARM64-30pct-200ms-FEC6-Game4-20261028.json"
    },
    {
      "platform": "Windows Server 2022 x64 real signed Npcap/Wintun and WSL2 Linux original Go TLS Rust M3/M4 raw/TUN",
      "scope": "Exact source4c6a7c0 actual two-OS fixed kernel UDP+TCP duplex, original Rust FixedMatureReadback Applied=1 uncensored: copied_source35 copied_parity66 auth_reverse51 positive2s9 covered2s9, owned Stop both. Whole seven-mode workflow FAIL because Game2/4 separate native capture EOF; not full profile/V2/CPU/physical PASS.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "4c6a7c03328033dff2534922de3ee6f45b06cca9",
      "evidence": "docs/evidence/M0/PLAN026-WINDOWS-FIXED-MATURE-SOURCE4C6-20261029.json"
    },
    {
      "platform": "Win signed NPF/Wintun ↔ Linux WSL2 original Go TLS/Rust",
      "scope": "H695 SOURCE6ece Fixed6 max 10Mbps250ms30% win/linux first.999648/.999447 and Stop; Linux true Fixed6 installed readback, Windows installed readback NOT instrumented.",
      "status": "PERFORMANCE_PASS",
      "source_sha": "6ece9eab653f46a716e8d3a0927fb74bec4819e8",
      "evidence": "docs/evidence/M0/PLAN027-H693-SOURCE6ECE-REAL-5-15-FIXED30-GAME4OFF-20261101.json"
    },
    {
      "platform": "Windows2025 signed NPF/Wintun original Go TLS/Rust ↔ WSL2 Linux true kernel",
      "scope": "H718 frozen SOURCEd066 Fixed6 highest 50Mbps each/25ms0%/60s authentic UDP/TCP first100% both and owned Stop PASS; same-origin RTT p99 63/69.862ms, Win full Go+Rust CPU49.4219/76.687s, RSS46.14MB. Linux Fixed6 native Installed confirmed; Windows Fixed independent Installed readback NOT INSTRUMENTED, no sameVM CPU AB or physical PASS.",
      "status": "PERFORMANCE_PASS",
      "source_sha": "d0661a2e110b523ad06b311da23fc1b7291442ba",
      "evidence": "docs/evidence/M0/PLAN027-H718-SOURCED066-ORIGINAL-FIXED50-REAL-20261101.json"
    },
    {
      "platform": "Windows2025 signed Npcap/Wintun↔WSL2 Linux original Go TLS+Rust highest Fixed6",
      "scope": "H721 frozen SOURCEd066 Fixed100Mbps each 25ms/0%/60s true initial UDP/TCP and both owned Stop, but first windows99.7456% / linux98.1900% FAIL <99.9, Linux TUN TX drop2503, generator CPU54.14s; Windows local NPF drop0. Real capacity/product failure; skip higher same Fixed zero-loss family, continue lower-rate loss and B. Parent and watcher logs recovered; duplicate post-pass Linux STOP_REQUEST_FAILED is second cleanup signal, H721 fixture avoids, no 100M PASS.",
      "status": "FAIL",
      "source_sha": "d0661a2e110b523ad06b311da23fc1b7291442ba",
      "evidence": "docs/evidence/M0/PLAN027-H721-SOURCED066-FIXED100-REAL-FAIL-20261101.json"
    },
    {
      "platform": "Windows2025 real signed NPF/Wintun original Go TLS+Rust ↔ Linux WSL2 raw/TUN",
      "scope": "H724 frozen SOURCEd066 Fixed6 50Mbps each/250ms15%/60s original native both UDP/TCP and owned Stop PASS, real first win99.4254%/Linux97.4935%, Linux TUN drops0/NPF0, Win Go+Rust CPU55.109s/78.375s (70.3% one core), RSS47.10MB; Linux residual2.5065% not full FEC <1% quality or p99 probe proof, Windows Fixed installed profile readback still NOT instrumented for OLD SOURCE. Distinct Fixed100 clean first failure remains.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "d0661a2e110b523ad06b311da23fc1b7291442ba",
      "evidence": "docs/evidence/M0/PLAN027-H724-SOURCED066-FIXED50-15PCT-ACTUAL-PASS-20261101.json"
    },
    {
      "platform": "native Linux x86_64/aarch64 original authenticated Normal Fixed",
      "scope": "H2195 native x86/ARM Fixed tls FEC source kind2 pad, actual M4 copied & real TCP/UDP/Stop PASS_SCOPED; parity unchanged.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "8a404a4f79227fde41286056f0c62c4d406f210a",
      "evidence": "docs/evidence/M0/PLAN029-H2195-LINUX-FEC-SOURCE-PADDING-X86-ARM64-FOUR-NATIVE-PASS-20261118.json"
    },
    {
      "platform": "Windows 2025 WinXDP/Wintun + Linux WSL2",
      "scope": "H2737 16/16 exact same-host original business, SHA256/CRC audited; Fixed clean and Fixed/Auto GE20, isolated 16-slot P2 vs prior P2. No broad performance/default promotion.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "e40baf056281ca9f08db513c767b956b01161677",
      "evidence": "docs/evidence/M0/20261205-H2737-WINDOWS-P2-SLOT-TUNE-RESULT.json"
    },
    {
      "platform": "Windows 2025 WinXDP/Wintun + Linux WSL2",
      "scope": "H2738 16/16 exact actual business, four ZIP SHA256/CRC and independent TCP/UDP accounting audited. Direct-source tune Windows CPU +6.4%, rejected. No performance promotion.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "7210bca487d1582deaefb38c9ec0296e1efe2723",
      "evidence": "docs/evidence/M0/20261205-H2738-WINDOWS-FEC-DIRECT-SOURCE-RESULT.json"
    },
    {
      "platform": "Windows 2025 WinXDP/Wintun + Linux WSL2",
      "scope": "H2739 16/16 actual business, independently audited business ZIPs and crossed TCP/UDP/Stop. M1 batch isolated Windows CPU +2.7% at capped 50Mbps; no performance promotion.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "08921b16ef4385198e399dcc813fc493fbc41a3d",
      "evidence": "docs/evidence/M0/20261205-H2739-WINDOWS-FEC-M1-BATCH-RESULT.json"
    },
    {
      "platform": "Windows 2025 WinXDP/Wintun + Linux WSL2",
      "scope": "H2740 P2-only saturation 11/12 exact; clean C2 actual RX rc3/connection reset/Stop failure; three ZIP SHA256/CRC and TCP/UDP accounting audited. No performance promotion.",
      "status": "FAIL",
      "source_sha": "9db22fb4614f64baeefaa50ac435d48699731b00",
      "evidence": "docs/evidence/M0/20261205-H2740-WINDOWS-P2-SATURATION-RESULT.json"
    },
    {
      "platform": "Windows 2025 WinXDP/Wintun + Linux WSL2",
      "scope": "H2741 P2-only saturation 10/12; Fixed GE20 C1 TX rc3 and B2 TX rc6, clean/Auto 4/4 each. Native builds pass. No promotion.",
      "status": "FAIL",
      "source_sha": "e84971b4457bdddfebe4f68d4958233ab2deee90",
      "evidence": "docs/evidence/M0/20261205-H2741-WINDOWS-DATAGRAM-AND-SATURATION-RESULT.json"
    },
    {
      "platform": "Windows 2025 WinXDP/Wintun + Linux WSL2",
      "scope": "H2743 long-gap native unit and Fixed GE20 P2-only saturation 4/4 exact; no throughput/CPU promotion, historical failures remain.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "33ad3d638613d045dee72248f7ebafb395d37804",
      "evidence": "docs/evidence/M0/20261205-H2743-WINDOWS-GAP-RECOVERY-RESULT.json"
    },
    {
      "platform": "Windows 2025 WinXDP/Wintun + Linux WSL2",
      "scope": "H2744 same-binary Fixed Strong vs Maximum P2, saturation GE20 exact 4/4; Strong no joint gain, no default promotion.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "5c94961dfc36611deaf3ec79d1ed614d02d45b84",
      "evidence": "docs/evidence/M0/20261205-H2744-P2-SATURATION-GRADE-RESULT.json"
    },
    {
      "platform": "Windows 2025 WinXDP/Wintun + Linux WSL2",
      "scope": "H2750 exact 12/12 same-host per-scene C/B/B/C, clean Fixed P2 down +10.9% throughput/-8.98% combined CPU/GiB, ACK density 49.44→12.16%; GE5 small change; clean upload -1.77%. No full directional, physical or default qualification.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "068970293b66ef15686c367270d42ecd3b5bc01c",
      "evidence": "docs/evidence/M0/20261206-H2750-DIRECTIONAL-READY-RELAY-RESULT.json"
    }
  ],
  "limitations": [
    "旧L来源的Fixed功能不自动证明现在HEAD所有模式或Windows可用。",
    "FEC parity与外层DATA修复是不同机制。",
    "H311 provenance index: H309 main33ed seven-mode native PASS; N0dd0767 independent one-sample PASS while aa931 FAIL remains; ARM64f7ee prebuilt 10M capacity success; Linux33ed loss1 old serial-echo FAIL.",
    "PLAN026 main candidate now routes Windows Fixed original TLS/OS admission to the existing two-worker Rust NativeAttachV2; authentic FixedStream source/parity, NPF copied-prefix settlement, FEC receive and Stop share the Normal owner. This source is an implementation candidate ONLY: no new exact-source Windows/Linux native functional/performance PASS until Actions; old Go pump no longer the default Fixed product path, historical PASS belongs to older source.",
    "H2693 late first systematic after heavy retirement candidate unverified.",
    "H2693 Fixed matched static GE20 upstream loss 1.19→1.05% /1.38→1.03%; H2694 RX slots NOT_RUN.",
    "Older exact verification and limitations archived at docs/devlog/M0/20261205-H2737-FEATURE-CARD-HISTORY.md",
    "P2 retained by user; H2740 saturated P2-only comparison NOT_RUN. Physical, NPF, Game, rotation, long-cycle Auto and product default remain separate.",
    "H2750 Windows existing ready FIFO same-flow DATA relay-read grouping candidate, exact product source 068970293b66ef15686c367270d42ecd3b5bc01c, native run47619173231 pending. No wire/default changes; initial Fixed P2 clean/GE5 download and clean upload only; Normal OFF, Game, NPF, physical and wider qualification remain NOT_RUN for this change."
  ],
  "promotion": null
}
```
