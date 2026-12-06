# H2764 exact dual-rust-tcp card history

Archive exact card at 2902e73e06943d0694ce97f782fcac19b6e93211 before bounded catalog compaction; no verification result or historical failure removed from repository.

```json
{
  "schema_version": 1,
  "id": "dual-rust-tcp",
  "name": "Dual native Rust TCP",
  "summary": "Linux old business splice retired: H2757 both native ISA Normal and representative ARM Fixed exact PASS. Windows real-IP retirement in progress; historical failures retained.",
  "owner": "M0",
  "stage": "experimental",
  "development_branch": "experiment/m0-dual-rust-tcp",
  "available_on": [
    "experiment/m0-dual-rust-tcp"
  ],
  "defaults": {
    "--dual-rust-tcp": "always enabled; explicit true remains accepted, false rejected as retired",
    "middle-cc": "BBR1; initial 600Mbps model seed; 500Mbps native pacing ceiling per Middle flow",
    "local-cc": "CUBIC",
    "linux-parity": "on; bounded pacing quantum32; 64MiB maximum buffers; 128KiB adjacent relay credit; native feedback mode0 both Middle endpoints (existing service lab override); both Linux endpoints bounded ingress-first",
    "middle-ack": "Linux ACK2, SACK compression, SACK preflush/no-reregister; Middle old SACK exception; H2661 experimental old DATA in-current-window exception bounded by existing RTO age and 1s, no TS.Recent or old window update",
    "native-M4": "Normal/Fixed/Auto actual attempt and train8 EDT; Game same-turn logical-ID first copied attempt, no credit for stagger/parity copies",
    "local-ready-GSO": "client on, no join required",
    "--tun-fq-maxrate-mbps": "0"
  },
  "usage": {
    "cli": "Linux client auto-IP, server verified lease routing. Native Rust TCP is the only public business TCP path in all modes. No tcp-proxy-cc/port; --dual-rust-tcp=false retired.",
    "config": "H2649 candidate common Middle profile and 500M ceiling; historical explicit lab overrides retained; no new product flags. Original MTU1460, no outer change.",
    "gui": "Not exposed"
  },
  "code_refs": [
    "crates/wbd-engine/src/v4_rust_tcp/mod.rs",
    "crates/wbd-engine/src/v4_rust_tcp/pktkit/vtcp/conn.rs",
    "crates/wbd-engine/src/v4_rust_tcp/ipv4.rs",
    "crates/wbd-engine/src/v4_rust_tcp/flow.rs",
    "crates/wbd-engine/src/v4_rust_tcp/linux_socket.rs",
    "crates/wbd-engine/src/v4_rust_tcp/linux_owner.rs",
    "crates/wbd-engine/src/v4_embedded_go.rs",
    "crates/wbd-engine/src/v4_owner_crypto.rs",
    "r0/go_overlay/internal/v4productcli/linux.go",
    "crates/wbd-platform/src/linux_tun_sink.rs",
    "crates/wbd-engine/src/v4_game_public_kernel.rs",
    "crates/wbd-engine/src/v4_rust_tcp/client_owner.rs",
    "crates/wbd-engine/src/v4_windows_rust_tcp.rs",
    "crates/wbd-engine/src/v4_rust_tcp/windows_direct_owner.rs"
  ],
  "doc_refs": [
    "docs/devlog/M0/20261204-M0-H2732-AUTO-FIXED-VALUE.md",
    "docs/evidence/M0/20261204-H2732-AUTO-FIXED-VALUE-RESULT.json",
    "docs/devlog/M0/20261204-M0-H2733-AUTO-LONG-CYCLE.md",
    "docs/evidence/M0/20261205-H2734-AUTO-LONG-CYCLE-RESULT.json",
    "docs/devlog/M0/20261205-M0-H2735-AUTO-MATCHED-EVIDENCE-HOLD.md",
    "docs/evidence/M0/20261205-H2735-AUTO-MATCHED-EVIDENCE-RESULT.json",
    "docs/devlog/M0/20261205-M0-H2736-WINDOWS-P2-COMMON-PIPELINE.md",
    "docs/evidence/M0/20261205-H2736-WINDOWS-P2-RESULT.json",
    "docs/devlog/M0/20261205-M0-H2737-WINDOWS-P2-SLOT-TUNE.md",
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
    "docs/devlog/M0/20261206-M0-H2747-DOWNLINK-SERIAL-OWNER-PROFILE.md",
    "docs/evidence/M0/20261206-H2754-SPLICE-WEAK-RESULT.json",
    "docs/devlog/M0/20261206-M0-H2755-RETIRE-LINUX-SPLICE.md",
    "docs/evidence/M0/20261206-H2755-RETIRE-SPLICE-BUILD-RESULT.json",
    "docs/devlog/M0/20261206-M0-H2756-RETIRE-SPLICE-QUALIFICATION.md",
    "docs/evidence/M0/20261206-H2756-RETIRE-SPLICE-NATIVE-RESULT.json",
    "docs/devlog/M0/20261206-M0-H2757-RETIRE-SPLICE-FIXTURE.md",
    "docs/evidence/M0/20261206-H2757-RETIRE-SPLICE-RESULT.json",
    "docs/evidence/M0/20261206-H2762-WINDOWS-RETIREMENT-BUILD-RESULT.json",
    "docs/evidence/M0/20261206-H2763-WINDOWS-REAL-IP-RETIREMENT-RESULT.json",
    "docs/devlog/M0/20261206-M0-H2764-WINDOWS-RETIREMENT-RESULT.md"
  ],
  "verification": [
    {
      "platform": "Hosted Windows WinXDP and Linux x86_64 WSL2",
      "scope": "H2699 focused GE20 360s: 6/10 crossed exact TCP, 5/10 exact TCP+Stop, all UDP sets exact; Normal four failures, Windows Game2 Stop timeout",
      "status": "FAIL",
      "source_sha": "f64c3774875848d1ba2cd380b26d55e418b38628",
      "evidence": "docs/evidence/M0/20261202-H2699-LIFECYCLE-FOCUS-RESULT.json"
    },
    {
      "platform": "Hosted WinXDP / WSL x86_64 / native ARM64",
      "scope": "H2708/H2709 exact same frozen product, 24/24 crossed TCP bytes/hash/EOF, UDP sequence sets and bilateral Stop; GE3 Normal and GE20 other modes at stated rates, seven CPU gates skipped; no physical or parity promotion",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "e718906a332bcd7dd68e2deacc2606cc493f22f6",
      "evidence": "docs/evidence/M0/20261203-H2709-FROZEN-COVERAGE-RESULT.json"
    },
    {
      "platform": "Linux ARM64 native namespaces",
      "scope": "H2711 8/8 actual same-host ABBA static GE20 180s each TCP25M each UDP5M, P1 loss 2.10457->0.64713%, P2 2.12983->0.16670%, CPU/GiB +6.21/+12.09%, opt-in only",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "22cb0066c3abd228cc87bb2614fbd1efba835a35",
      "evidence": "docs/evidence/M0/20261203-H2711-MAXIMUM-PIPELINE-RESULT.json"
    },
    {
      "platform": "Linux ARM64 native namespaces",
      "scope": "H2713 8/8 exact native ABBA TCP/hash/EOF, UDP sets and Stop per original job JSON",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "a2a8fdca79139598dde1babf28cee62cf3438f63",
      "evidence": "docs/evidence/M0/20261203-H2713-PIPELINE-WORKSPACE-RESULT.json"
    },
    {
      "platform": "Linux native x86_64/ARM64 and ARM64 namespaces",
      "scope": "H2731 exact 5 ZIPs and 4/4 raw crossed business/Stop; faster down reduces wire/CPU but residual +69.96%, p99 +6.83%; policy tradeoff rejected",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "0293edc02d2a5cbe50a1a299103c94cf0d808de5",
      "evidence": "docs/evidence/M0/20261204-H2731-AUTO-MATCHED-GAP-RESULT.json"
    },
    {
      "platform": "Windows native build/test",
      "scope": "H2731 7 actual actor tests and AEAD pass; binary hashes verified; Windows dynamic NOT_RUN",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "0293edc02d2a5cbe50a1a299103c94cf0d808de5",
      "evidence": "docs/evidence/M0/20261204-H2731-AUTO-MATCHED-GAP-RESULT.json"
    },
    {
      "platform": "Linux ARM64 native namespaces",
      "scope": "H2732 same exact product 4/4 raw crossed TCP/UDP/Stop; 300s Auto vs Fixed Strong: -1.83% wire, .3451/.2917% UDP residual, no joint short-cycle gain; 4 ZIP SHA256/CRC and native hashes verified",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "03872dfe6c1e9a4cd2e4b029fa3d138d52b1fdeb",
      "evidence": "docs/evidence/M0/20261204-H2732-AUTO-FIXED-VALUE-RESULT.json"
    },
    {
      "platform": "Windows native build/test",
      "scope": "H2732 six actual actor regressions and AEAD, DLL/exe hashes; no Windows dynamic runtime",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "03872dfe6c1e9a4cd2e4b029fa3d138d52b1fdeb",
      "evidence": "docs/evidence/M0/20261204-H2732-AUTO-FIXED-VALUE-RESULT.json"
    },
    {
      "platform": "Linux native x86_64/ARM64",
      "scope": "H2733 ordinary F2Control PASS; added tagged test compile fails in historical RAW probe fixture; full native qualification FAIL, 660s business NOT_RUN",
      "status": "FAIL",
      "source_sha": "703b4dd094b4bb1c4b724e56c2f51703cffd395c",
      "evidence": "docs/evidence/M0/20261204-H2733-AUTO-LONG-CYCLE-RESULT.json"
    },
    {
      "platform": "Windows native build/test",
      "scope": "H2733 392 TCP and AEAD pass, Auto 6/7; worst-target fixture partial overlaps definite slow loss; release qualification FAIL",
      "status": "FAIL",
      "source_sha": "703b4dd094b4bb1c4b724e56c2f51703cffd395c",
      "evidence": "docs/evidence/M0/20261204-H2733-AUTO-LONG-CYCLE-RESULT.json"
    },
    {
      "platform": "Linux ARM64 native namespaces",
      "scope": "H2734 original job JSON 4/4 exact TCP and UDP accounting/Stop; first rise +4–8s, both client recovery down absent within240s; no independent ZIP audit",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "6edd4b1b42628a0fc0c8c5442104d6d0de3b437e",
      "evidence": "docs/evidence/M0/20261205-H2734-AUTO-LONG-CYCLE-RESULT.json"
    },
    {
      "platform": "Windows 2025 WinXDP/Wintun + Linux WSL2",
      "scope": "H2736 Fixed/Auto GE20 same-host P2/P0 8/8 exact; both-end copied mixed P2, exact TCP and UDP accounting/Stop. Clean and overall FAIL; no performance/default promotion.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "45a2e555ce7f075d669e77c502d4452e6610d9c8",
      "evidence": "docs/evidence/M0/20261205-H2736-WINDOWS-P2-RESULT.json"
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
    },
    {
      "platform": "Linux native x86_64/ARM64",
      "scope": "H2754 16/16 crossed weak bulk, 256/256 exact short echoes and bilateral Stop. 400ms IID1%, current Rust up/down faster in all four same-host comparisons; ARM down short max3.405s vs1.405s, retained limitation.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "068970293b66ef15686c367270d42ecd3b5bc01c",
      "evidence": "docs/evidence/M0/20261206-H2754-SPLICE-WEAK-RESULT.json"
    },
    {
      "platform": "Linux native x86_64/ARM64",
      "scope": "H2755 post-retirement build failed in Go test compilation: stale cfg.dualRustTCP references; native business NOT_RUN.",
      "status": "FAIL",
      "source_sha": "47ec85a4ca6f77bba5412a8fae9bd16d708a5ad3",
      "evidence": "docs/evidence/M0/20261206-H2755-RETIRE-SPLICE-BUILD-RESULT.json"
    },
    {
      "platform": "Linux native x86_64/ARM64",
      "scope": "H2756 exact builds and core step PASS; raw Normal bidirectional TCP/UDP/eight concurrent and bilateral Stop on both ISA, no old symbols/CLI. Overall FAIL because fixture expects absent research snapshots; ARM Fixed NOT_RUN.",
      "status": "FAIL",
      "source_sha": "b1e1a43f8500c023b3d325986b73d4a4f0b705a5",
      "evidence": "docs/evidence/M0/20261206-H2756-RETIRE-SPLICE-NATIVE-RESULT.json"
    },
    {
      "platform": "Linux native x86_64/ARM64",
      "scope": "H2757 both native build/core and Normal exact TCP/UDP/Stop PASS; ARM Fixed Maximum GE5 400ms exact 5.54GB, 381.95Mbps. Scoped retirement complete; no performance comparison.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "cc4e5d0b9753349a004afb92dfeefc06fbde8f41",
      "evidence": "docs/evidence/M0/20261206-H2757-RETIRE-SPLICE-RESULT.json"
    },
    {
      "platform": "Windows WinXDP + frozen H2757 Linux",
      "scope": "H2762 433 test executions, release build PASS; H2763 Normal DNS/lifecycle and mixed exact TCP/UDP/Stop PASS, original postcheck path failure independently adjudicated.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "e29e65cd9f982a5daf61b5e0c0f367f24363e5d7",
      "evidence": "docs/evidence/M0/20261206-H2763-WINDOWS-REAL-IP-RETIREMENT-RESULT.json"
    },
    {
      "platform": "Windows Game4 Fixed + frozen H2757 Linux",
      "scope": "H2763 actual 180s mixed TCP exact (Direct 125.00, Tunnel 107.57Mbps), DNS and Stop PASS; Tunnel UDP missing438/112490; overall incomplete. No matched regression or performance claim.",
      "status": "FAIL",
      "source_sha": "e29e65cd9f982a5daf61b5e0c0f367f24363e5d7",
      "evidence": "docs/evidence/M0/20261206-H2763-WINDOWS-REAL-IP-RETIREMENT-RESULT.json"
    }
  ],
  "limitations": [
    "Exact preceding card retained at docs/devlog/M0/20261204-H2733-DUAL-RUST-TCP-FEATURE-CARD-HISTORY.md",
    "H2731 performance tradeoff rejected; H2732 exact H2730 policy restored; same-binary dynamic Auto vs Fixed Strong NOT_RUN. No default, physical, Windows runtime, shared actor or broader capacity promotion.",
    "H2733 business NOT_RUN; H2734 test-scope/timing corrections only pending. Historical tagged RAW tests not qualified. No global default or physical promotion.",
    "H2735 matched partial evidence 120s interval candidate NOT_RUN; no default/physical/Windows dynamic promotion.",
    "H2736 Windows same-source P0/P2 original native carrier candidate NOT_RUN; NPF and physical qualification separate; defaults and Game unchanged.",
    "Older exact verification and limitations archived at docs/devlog/M0/20261205-H2737-FEATURE-CARD-HISTORY.md",
    "P2 retained by user; H2740 saturated P2-only comparison NOT_RUN. Physical, NPF, Game, rotation, long-cycle Auto and product default remain separate.",
    "H2750 Windows existing ready FIFO same-flow DATA relay-read grouping candidate, exact product source 068970293b66ef15686c367270d42ecd3b5bc01c, native run47619173231 pending. No wire/default changes; initial Fixed P2 clean/GE5 download and clean upload only; Normal OFF, Game, NPF, physical and wider qualification remain NOT_RUN for this change.",
    "H2755 removes old Linux business splice implementation and CLI, no public false selection. Existing lower-level non-product test/handoff branches and historical frozen fixture code not represented as retired product. No whole-package or physical promotion."
  ],
  "promotion": null
}
```
