# H2831 exact pre-compaction feature cards

Retain every H2830 card field and historical verification here before compacting the live 16KiB bounded catalog. H2830 catalog failure is not erased.

## dual-rust-tcp

```json
{
  "schema_version": 1,
  "id": "dual-rust-tcp",
  "name": "Dual native Rust TCP",
  "summary": "H2829 scoped dual-ISA same-host RACK partition reuse improves GE0 forward-jitter TCP ~8% with modest clean throughput cost; retained research candidate, not promoted. Earlier W1/L4/retirement evidence retained. Recovery Probe and Head Repair default OFF; explicit lab only.",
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
    "--tun-fq-maxrate-mbps": "0",
    "Linux Game server RAW TX": "H2777 candidate: cold request 1MiB/lane, kernel capped; H2776 actual 2MiB; no new runtime setting",
    "Linux Normal FEC server RAW TX": "H2780 verified scoped: cold request1MiB each owned server FEC socket, kernel capped (2MiB actual14/14); server late adaptation removed, client unchanged"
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
    "docs/devlog/M0/20261207-H2780-dual-rust-tcp-CARD-HISTORY.md",
    "docs/evidence/M0/20261206-H2763-WINDOWS-REAL-IP-RETIREMENT-RESULT.json",
    "docs/devlog/M0/20261206-M0-H2764-WINDOWS-RETIREMENT-RESULT.md",
    "docs/devlog/M0/20261206-H2764-DUAL-RUST-TCP-FEATURE-CARD-HISTORY.md",
    "docs/devlog/M0/20261206-M0-H2765-CATALOG-HISTORY.md",
    "docs/evidence/M0/20261206-H2776-GAME4-RAW-TX-CAPACITY-RESULT.json",
    "docs/devlog/M0/20261206-M0-H2777-GAME-RAW-CAPACITY-DEFAULT.md",
    "docs/evidence/M0/20261206-H2777-GAME-RAW-CAPACITY-DEFAULT-RESULT.json",
    "docs/devlog/M0/20261206-M0-H2778-GAME4-UPLINK-IDENTITY.md",
    "docs/evidence/M0/20261207-H2778-UPLINK-AND-NORMAL-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2779-NORMAL-FEC-COLD-CAPACITY.md",
    "docs/evidence/M0/20261207-H2779-NORMAL-FEC-COLD-CAPACITY-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2780-NORMAL-FEC-CAPACITY-DEFAULT.md",
    "docs/evidence/M0/20261207-H2780-NORMAL-FEC-CAPACITY-DEFAULT-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2781-FINAL-NATIVE-AND-INTEGRATION-INVENTORY.md",
    "docs/evidence/M0/20261207-H2781-FINAL-NATIVE-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2782-RETIRE-KERNEL-RELAY.md",
    "docs/evidence/M0/20261207-H2782-H2783-RETIREMENT-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2784-GAME4-OFF-UDP-IDENTITY.md",
    "docs/evidence/M0/20261207-H2784-GAME4-OFF-UDP-IDENTITY-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2785-DNS-TCP-NAT-RETIREMENT.md",
    "docs/evidence/M0/20261207-H2785-DNS-TCP-NAT-BUILD-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2786-DNS-NAT-FUNCTIONAL-QUAL.md",
    "docs/evidence/M0/20261207-H2786-DNS-NAT-FUNCTIONAL-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2787-NATIVE-DIRECTION-ABBA.md",
    "docs/evidence/M0/20261207-H2787-NATIVE-DIRECTION-ABBA-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2788-DIRECTION-DELAY-PLACEMENT.md",
    "docs/evidence/M0/20261207-H2789-DIRECTION-PLACEMENT-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2790-W3-FINAL-250-PAIR.md",
    "docs/evidence/M0/20261207-H2790-W3-250-OLD-A-FAIL-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2791-WINDOWS-UPLINK-SENDER-DISCRIMINATION.md",
    "docs/evidence/M0/20261207-H2791-UDP-UP-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2792-ARCHITECTURE-DIRECTION-DISCRIMINATION.md",
    "docs/evidence/M0/20261207-H2792-UDP-DIRECTION-INCOMPLETE.json",
    "docs/devlog/M0/20261207-M0-H2793-UDP-PACER-AND-NATIVE-PARALLEL.md",
    "docs/devlog/M0/20261207-M0-H2794-PARALLEL-OWNER-CARRIER-ARCHITECTURE.md",
    "docs/evidence/M0/20261207-H2793-UDP-DIRECTION-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2795-WINDOWS-OWNER-BUILD-RECEIPT.md",
    "docs/evidence/M0/20261207-H2794-PARALLEL-ARCHITECTURE-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2796-W1-SAME-BINARY-QUALIFICATION.md",
    "docs/evidence/M0/20261207-H2795-WINDOWS-OWNER-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2797-LINUX-CLIENT-DIRECT-SOURCE-OWNER.md",
    "docs/evidence/M0/20261207-H2796-W1-SAME-BINARY-PARTIAL-RESULT.json",
    "docs/devlog/M0/20261207-M0-H2798-WINDOWS-DIRECT-READY-AND-RX-INTERLEAVE.md",
    "docs/evidence/M0/20261213-H2829-ISOLATED-RESULT.json",
    "docs/devlog/M0/20261213-M0-H2830-OUTER-REORDER-RECOVERY.md"
  ],
  "verification": [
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
    },
    {
      "platform": "Windows WinXDP + Linux x86_64 WSL2",
      "scope": "H2777 Game2 OFF/Fixed and Game4 OFF 180s real mixed exact UDP/TCP/DNS/rotation/Stop; each server RAW effective2MiB. All CPU gates skipped, no perf/physical claim.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "bcdc97ef5c566aaa8b32e4d391c083bd8e806034",
      "evidence": "docs/evidence/M0/20261206-H2777-GAME-RAW-CAPACITY-DEFAULT-RESULT.json"
    },
    {
      "platform": "Windows WinXDP + Linux x86_64 WSL2",
      "scope": "H2777 Game4 Fixed five exact upstream missing before Linux TUN; all origin returns received, crossed TCP and Stop pass, original job FAIL. No exact missing cause.",
      "status": "FAIL",
      "source_sha": "bcdc97ef5c566aaa8b32e4d391c083bd8e806034",
      "evidence": "docs/evidence/M0/20261206-H2777-GAME-RAW-CAPACITY-DEFAULT-RESULT.json"
    },
    {
      "platform": "Windows WinXDP + Linux x86_64 WSL2",
      "scope": "H2778 Game4 Fixed 180s all112490 UDP exact, Wintun/offer/published/TUN/app identities, TCP hashes and Stop. Prior gap not reproduced; diagnostic source, no perf/physical claim.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "d63565c5494a3916f24e39e73fc2956cd384bcf6",
      "evidence": "docs/evidence/M0/20261207-H2778-UPLINK-AND-NORMAL-RESULT.json"
    },
    {
      "platform": "Windows WinXDP + Linux x86_64 WSL2",
      "scope": "H2778 Fixed/Auto 6/10 downstream UDP missing after complete TUN; TCP exact and Stop. Original overall FAIL.",
      "status": "FAIL",
      "source_sha": "d63565c5494a3916f24e39e73fc2956cd384bcf6",
      "evidence": "docs/evidence/M0/20261207-H2778-UPLINK-AND-NORMAL-RESULT.json"
    },
    {
      "platform": "Windows WinXDP + Linux WSL2 x86_64",
      "scope": "H2779 same-host Fixed AB/Auto BA cold capacity both exact180s, EAGAIN0 vs237/185; defaults incomplete. No performance/physical qualification.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "bcdc97ef5c566aaa8b32e4d391c083bd8e806034",
      "evidence": "docs/evidence/M0/20261207-H2779-NORMAL-FEC-COLD-CAPACITY-RESULT.json"
    },
    {
      "platform": "Windows WinXDP + Linux WSL2 x86_64",
      "scope": "H2780 final Fixed/Auto each112491 UDP exact, TCP crossed SHA/EOF, DNS10/echo14, real rotation/Stop, actual cold2MiB14/14 no server adaptation; dual ISA build PASS. CPU gates skipped; no physical/performance claim.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "1da7bb24c9c410ba9e521b7d308d147985f7ef77",
      "evidence": "docs/evidence/M0/20261207-H2780-NORMAL-FEC-CAPACITY-DEFAULT-RESULT.json"
    },
    {
      "platform": "Linux native x86_64/ARM64",
      "scope": "H2781 frozen H2780 seven modes per ISA, 13/14 job success; x86 Game4 OFF exact TCP/Stop, 5 upstream and 1 downstream UDP missing, strict zero-loss gate FAIL. Failure artifact independently audited; other success artifacts not independently re-audited.",
      "status": "FAIL",
      "source_sha": "1da7bb24c9c410ba9e521b7d308d147985f7ef77",
      "evidence": "docs/evidence/M0/20261207-H2781-FINAL-NATIVE-RESULT.json"
    },
    {
      "platform": "Windows native",
      "scope": "H2782 original Go client, native platform readiness and Rust test selections, ISA-L release DLL PASS. H2783 833 governance maintenance tests pass on tests-only follow-up. No real business claim.",
      "status": "BUILD_PASS",
      "source_sha": "bcf199cec6784e007d7a6634f2e40df5474ba258",
      "evidence": "docs/evidence/M0/20261207-H2782-H2783-RETIREMENT-RESULT.json"
    },
    {
      "platform": "Linux native x86_64",
      "scope": "H2784 original H2780 frozen 180s Game4 OFF exact112497 UDP, all 3 pcap sets independently audited, TCP crossed hash/EOF, 5 rotations and Stop. H2781 loss not reproduced; not a fix or physical claim.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "1da7bb24c9c410ba9e521b7d308d147985f7ef77",
      "evidence": "docs/evidence/M0/20261207-H2784-GAME4-OFF-UDP-IDENTITY-RESULT.json"
    },
    {
      "platform": "Windows native",
      "scope": "H2785 DNS NAT3/3, DNS actor5/5, Rust TCP394/394 and release Go/ISA-L DLL build; ZIP and actual binary identities checked. No live DNS claim.",
      "status": "BUILD_PASS",
      "source_sha": "195ad737199456f8f5a660c3fb1706873e8123a2",
      "evidence": "docs/evidence/M0/20261207-H2785-DNS-TCP-NAT-BUILD-RESULT.json"
    },
    {
      "platform": "Windows WinXDP + Linux WSL2 x86_64",
      "scope": "H2786 exact H2785/H2780 frozen product: 10/10 DNS original byte answers, 14/14 real IP echoes, lifecycle reset/abort/same socket 75 exchanges, 2 rotations, route cleanup and bilateral Stop. Old NAT inactive. Both ZIPs audited. No performance/physical claim.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "195ad737199456f8f5a660c3fb1706873e8123a2",
      "evidence": "docs/evidence/M0/20261207-H2786-DNS-NAT-FUNCTIONAL-RESULT.json"
    },
    {
      "platform": "Linux native x86_64",
      "scope": "H2787 same frozen H2780, 4/4 120s Fixed Maximum P2 400ms exact TCP, no actual qdisc or ingress/Shared-TUN full drops. Down389.66/up370.66Mbps; scoped same-host diagnostic not physical or promotion.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "1da7bb24c9c410ba9e521b7d308d147985f7ef77",
      "evidence": "docs/evidence/M0/20261207-H2787-NATIVE-DIRECTION-ABBA-RESULT.json"
    },
    {
      "platform": "Windows WinXDP + Linux WSL2",
      "scope": "H2789 frozen H2785/H2780 4/4 actual clean 400ms total delay Fixed Maximum P2 down exact. Placement 200/200 vs1/399 no benefit, CPU gate SKIPPED_CPU. No physical or old/new performance promotion.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "1da7bb24c9c410ba9e521b7d308d147985f7ef77",
      "evidence": "docs/evidence/M0/20261207-H2789-DIRECTION-PLACEMENT-RESULT.json"
    },
    {
      "platform": "Windows WinXDP + Linux WSL2",
      "scope": "H2790 old A actual RX worker rc=3, reset/incomplete and route cleanup error; B NOT_RUN. CPU matched9V45 but not paired or performance qualified.",
      "status": "FAIL",
      "source_sha": "26b11e2da236e909b73f461964c52d5a86d42dca",
      "evidence": "docs/evidence/M0/20261207-H2790-W3-250-OLD-A-FAIL-RESULT.json"
    },
    {
      "platform": "Native Linux x86_64 and aarch64",
      "scope": "H2829 16 exact TCP paired arms, four native builds and core tests; jitter +8.0/+8.0% throughput, CPU/GiB -7.1/-4.2%; clean -1.1/-1.8% throughput. Research candidate, Windows/real loss not yet qualified.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "c6f3423c210d4a3ceda78b3a2e8f9a5ef08423fb",
      "evidence": "docs/evidence/M0/20261213-H2829-ISOLATED-RESULT.json"
    }
  ],
  "limitations": [
    "Earlier exact history retained in docs/devlog/M0/20261207-H2780-dual-rust-tcp-CARD-HISTORY.md",
    "H2733 business NOT_RUN; H2734 test-scope/timing corrections only pending. Historical tagged RAW tests not qualified. No global default or physical promotion.",
    "H2735 matched partial evidence 120s interval candidate NOT_RUN; no default/physical/Windows dynamic promotion.",
    "H2736 Windows same-source P0/P2 original native carrier candidate NOT_RUN; NPF and physical qualification separate; defaults and Game unchanged.",
    "Older exact verification and limitations archived at docs/devlog/M0/20261205-H2737-FEATURE-CARD-HISTORY.md",
    "P2 retained by user; H2740 saturated P2-only comparison NOT_RUN. Physical, NPF, Game, rotation, long-cycle Auto and product default remain separate.",
    "H2750 Windows existing ready FIFO same-flow DATA relay-read grouping candidate, exact product source 068970293b66ef15686c367270d42ecd3b5bc01c, native run47619173231 pending. No wire/default changes; initial Fixed P2 clean/GE5 download and clean upload only; Normal OFF, Game, NPF, physical and wider qualification remain NOT_RUN for this change.",
    "H2755 removes old Linux business splice implementation and CLI, no public false selection. Existing lower-level non-product test/handoff branches and historical frozen fixture code not represented as retired product. No whole-package or physical promotion.",
    "H2764 exact preceding card including H2699–H2732 verification retained in docs/devlog/M0/20261206-H2764-DUAL-RUST-TCP-FEATURE-CARD-HISTORY.md; older historical failures and accepted source evidence unchanged.",
    "H2829 feature-catalog omission recovered by H2830; prior failure remains. Middle Recovery Probe/Head Repair defaults OFF, not outer repair; H2813 historical product lacks new probe."
  ],
  "promotion": null
}

```

## outer-opportunistic-repair

```json
{
  "schema_version": 1,
  "id": "outer-opportunistic-repair",
  "name": "外层机会式重传",
  "summary": "Normal v3 真实 ACK/SACK、半量有界 shadow、同原 PN/Seq/密文最多一次外观重传，9% pace/10% 线字节限额；Game2/4 Linux 最终源原生双端七场通过，Windows 历史独立签名原生七场通过但最终源码未重测原生 CPU；M0 于 2026-11-24 按用户指令作范围限定集成收口，仍保持未覆盖平台的资格开放。",
  "owner": "M0",
  "stage": "experimental",
  "development_branch": "experiment/fec-network-tuning",
  "available_on": [
    "integration/w168-freeze-windows-adapter-20261026",
    "main",
    "experiment/m0-029-throughput-arm-fair"
  ],
  "defaults": {
    "--outer-repair": "on（默认）",
    "rollback": "off",
    "windows-v3": "outer-opportunistic-v3"
  },
  "usage": {
    "cli": "Linux --outer-repair on|off；Windows native策略和只读状态按实际owner",
    "config": "公开V4 CLI有开关，不能宣称旧Go配置全部映射",
    "gui": "无完整Windows GUI逐方向修复策略操作的同源证据"
  },
  "code_refs": [
    "r0/go_overlay/internal/v4productcli/linux.go",
    "crates/wbd-recovery/src/budget.rs",
    "crates/wbd-recovery/src/global_sparse.rs",
    "crates/wbd-recovery/src/outer_ack.rs",
    "crates/wbd-recovery/src/receipt.rs",
    "crates/wbd-engine/src/v4_windows_owner.rs",
    "crates/wbd-engine/src/v4_windows_native_runtime.rs",
    "tools/m0_wl_outer_repair_verify.py",
    "crates/wbd-platform/src/ipv4_tcp.rs",
    "crates/wbd-platform/src/rx_ipv4_tcp.rs",
    "crates/wbd-engine/src/v4_embedded_go.rs",
    "crates/wbd-engine/src/v4_game_cosmetic_outer.rs",
    "crates/wbd-engine/src/v4_game_public_kernel.rs",
    "crates/wbd-engine/src/v4_windows_game_outer.rs",
    "crates/wbd-engine/src/v4_windows_game_native_runtime.rs",
    "crates/wbd-platform/src/linux_raw_carrier.rs"
  ],
  "doc_refs": [
    "docs/devlog/M0/20261031-PLAN027-H555-STRUCTURAL-REAL-GAP-FIFO.md",
    "docs/devlog/M0/20261031-PLAN027-H573-GAME-EXTERNAL-ACTIONS-AND-V3-PACED-LIFETIME.md",
    "docs/devlog/M0/20261031-PLAN027-H580-AUTH-GAP-NO-SECOND-RTT.md",
    "docs/evidence/M0/PLAN027-H920-SCOPED-CLOSEOUT-20261102.json",
    "docs/devlog/M0/20261102-PLAN027-H921-FEATURE-BOUND-AND-SOURCE-FIX.md",
    "docs/devlog/M0/20261106-PLAN028-H1274-ARM64-30MIN-FIVE-CLIENT-ROTATION-STRESS.md",
    "docs/devlog/M0/20261123-GAME-NORMAL-OUTER-REWRITE-WIP.md",
    "docs/evidence/M0/20261124-M0-OUTER-OPPORTUNISTIC-V3-SCOPED-CLOSEOUT.json",
    "docs/evidence/M0/20261124-OUTER-REPAIR-FEATURE-VERIFICATION-ARCHIVE.json",
    "docs/evidence/M0/20261213-H2829-ISOLATED-RESULT.json",
    "docs/devlog/M0/20261213-M0-H2830-OUTER-REORDER-RECOVERY.md"
  ],
  "verification": [
    {
      "platform": "Linux x86_64 original Go TLS / Rust raw M4 TUN original real client+server, isolated netns",
      "scope": "New Linux dual source b9c after c589 shared 1.2s v3 bounded retention; 50/100Mbps each ×1/5/10/30% tc each ×50/150/300ms o … ve PASS, 10/12 100M native PASS, 2/12 100M 50ms pacing catch-up INCONCLUSIVE.",
      "status": "CAPACITY_LIMITED",
      "source_sha": "b9c2c1707c917816c6d615a5283c9ea2329ee6b5",
      "evidence": "docs/evidence/M0/PLAN026-LINUX-DUAL-SOURCEB9C2-50M-12-SIGNED-20261029.json"
    },
    {
      "platform": "Windows2025 signed Npcap/Wintun + WSL2 Linux original Go TLS/Rust",
      "scope": "New SOURCE787ad4 Normal/off 10Mbps each 250ms true 30% netem 60s; first 70.1962/70.1991%, frozen retransmit R0 and candidate_first0 both, Stop PASS; live ACK opportunistic repair FAIL despite carrier pass",
      "status": "FAIL",
      "source_sha": "787ad4c900f3bae867c5c9556c4702339deef8cb",
      "evidence": "docs/evidence/M0/PLAN027-H500-A4-A5-C50-OFF30-NEW-SOURCE-20261030.json"
    },
    {
      "platform": "Windows2025 signed Wintun/Npcap↔WSL2 original Go TLS Linux raw/TUN",
      "scope": "PLAN027 H501 10Mbps both/250ms/true 30% tc/60s. Both original immutable real retries, native owned Stop PASS; Windows R/F1.39%, R/(F+R+C)1.37%, Linux R/F4.34%. No business recovery improvement or 1/5/10/30 matrix proven.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "0b7391a182f05947419c1211f01058b4798370a3",
      "evidence": "docs/evidence/M0/PLAN027-H503-RECOVERED-H501-LIVE-REPAIR-AND-TIER-20261030.json"
    },
    {
      "platform": "Windows2025 x64 signed Npcap/Wintun + WSL2 Linux original Go TLS/Rust",
      "scope": "SOURCE1644 true Normal/off 50Mbps each/150ms one-way/0% tc/60s: Windows first 99.9995% (not exact-zero), Linux first100% … ndows R0. Scoped no-loss low-repair PASS, source C100/A/B/C still incomplete.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "1644df34d241d487c5c5eb704a1a0a2e5f506f5e",
      "evidence": "docs/evidence/M0/PLAN027-H510-RECOVERED-SOURCE1644-NOLOSS-AND-GOV-20261030.json"
    },
    {
      "platform": "Windows2025 signed NPF/Wintun ↔ Linux WSL2 original TLS/Rust raw/TUN",
      "scope": "SOURCE1644 Normal/off 50Mbps each/150ms true 1/5/10% netem/60s source-locked Actions. First follows true injected loss, St … is is outer presentation shortfall, NOT a complete opportunistic repair PASS.",
      "status": "FAIL",
      "source_sha": "1644df34d241d487c5c5eb704a1a0a2e5f506f5e",
      "evidence": "docs/evidence/M0/PLAN027-H513-SOURCE1644-TRUE-NATIVE-RECOVERY-20261030.json"
    },
    {
      "platform": "Windows signed Npcap/Wintun + Linux original TLS/Rust SOURCE H533",
      "scope": "Latest user-scoped old ACK gap abandonment, true Normal/off 0%/30% independent new SOURCE tests pending; no repair-percentage floor.",
      "status": "NOT_RUN",
      "source_sha": null,
      "evidence": null
    },
    {
      "platform": "Windows signed Npcap/Wintun and Linux WSL2 Rust original owner",
      "scope": "H537 SOURCE080 genuine Native Normal/off 10Mbps each 250ms/0% 60s, first100% both, Win R0 Linux R0, no excess no-loss retransmission, true UDP/TCP/Stop. One-scene only; 30% future opportunities NOT_RUN.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "08069b1513a9cba61d0b315dde03505f97ef796c",
      "evidence": "docs/evidence/M0/PLAN027-H537-SOURCE080-TRUE-NATIVE-NOLOSS-20261030.json"
    },
    {
      "platform": "Windows Npcap/Wintun Go TLS + WSL2 Linux Rust original SOURCE080",
      "scope": "H538 exact same binary 10Mbps each/250ms/30pct 60s source080, genuine tc loss, first70.0254/70.0708%, Win300/Linux180 immu … g; 0pct baseline R0. No recovery rate floor or same-VM A/B improvement claim.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "08069b1513a9cba61d0b315dde03505f97ef796c",
      "evidence": "docs/evidence/M0/PLAN027-H538-SOURCE080-TRUE-30P-OPPORTUNISTIC-REPAIR-20261030.json"
    },
    {
      "platform": "True signed Windows NPF/Wintun Go TLS vs Linux WSL2 Rust TUN",
      "status": "FUNCTIONAL_PASS",
      "scope": "H545 product SOURCEba8d new feedback-tail candidate, real 0%/10M each/250ms/60s first100% both, Win F86397074 R0 C215130 Linux F85007731 R0, owned Stop. 1/5/15/30% ratio UNVERIFIED.",
      "source_sha": "ba8d999aa806800cfb562ed34dfd738a98fb45bc",
      "evidence": "docs/evidence/M0/PLAN027-H545-SOURCEBA8D-REAL-ZERO-ORIGINAL-20261030.json"
    },
    {
      "platform": "Windows2025 signed Npcap/Wintun+WSL2 Linux Rust original Go TLS",
      "scope": "PLAN027 H566 original SOURCE525 Normal/off true 0/1/5/15/30pct 10Mbps each 250ms 60s, 0pct both R0, true damaged Windows R … at 15/30. NOT the old narrower half-loss ratio target, no CPU speed-up claim.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "52566af216edf9dee4068f0bb8bfd0fb8d18dfcb",
      "evidence": "docs/evidence/M0/PLAN027-H566-SOURCE525-RECOVERED-TWELVE-SCENES-20261031.json"
    },
    {
      "platform": "Windows2025 NPF/Wintun+Linux WSL2 raw/TUN",
      "scope": "H579 same frozen SOURCEd5e true original Windows/WSL2 Normal off 10Mbps each 250ms 0pct 60s: first Windows99.999%, Linux10 … , Win CPU5.869% one core RSS42.4MB; no same-VM CPU gain or one-way p99 proof.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "d5e7e3eca7b4988419ca60e008f2644aea775629",
      "evidence": "docs/evidence/M0/PLAN027-H579-SOURCED5E7-TRUE-ZERO-AND-REUSED-TIERS-INFLIGHT-20261031.json"
    },
    {
      "platform": "Windows2025 original signed NPF/Wintun + Linux WSL2 raw/TUN",
      "scope": "H583 source d5e original 1/5/15/30% + Game2/4 highestFEC real Windows/Linux UDP/TCP/Stop PASS; exact F/R/C and parity in evidence, no later-source inference.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "d5e7e3eca7b4988419ca60e008f2644aea775629",
      "evidence": "docs/evidence/M0/PLAN027-H583-SOURCED5E7-FIVE-RATE-AND-GAME-FEC-20261031.json"
    },
    {
      "platform": "Win NPF/Wintun + WSL2 Linux",
      "scope": "H586 SOURCEcb475 real 0/1/5/15/30 10M/250ms/60s two-OS UDP/TCP/Stop PASS; 1% Win R/F0.4575%, Linux0.4815%.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "cb475c89a29bc79c1608b747e76e136fd9341500",
      "evidence": "docs/evidence/M0/PLAN027-H586-SOURCECB475-REAL-RATES-FIXED50-20261031.json"
    },
    {
      "platform": "Windows original signed NPF/Wintun + Linux WSL2 true kernel netem1%",
      "scope": "H683 binary SOURCE6ece, real 10Mbps/250ms/1%/60s tc dropped997/1021; win source F86398470/R387275/C188903 bytes R/F0.4482% … top PASS. SCOPED Windows ledger only, product bilateral repair NOT qualified.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "6ece9eab653f46a716e8d3a0927fb74bec4819e8",
      "evidence": "docs/evidence/M0/PLAN027-H685-SOURCE6ECE-REAL-LOSS1-FRC-WIN-20261101.json"
    },
    {
      "platform": "Windows signed NPF/Wintun ↔ Linux WSL2 true 30% kernel netem",
      "scope": "H688 SOURCE6ece 10Mbps/250ms30%/60s Win/Lin first0.7239/0.726303, true tc drops33587/33549; Win F86375643 R7622620 C160349 … CP+Stop PASS. True bilateral repair NOT qualified; RTT probes missing247/292.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "6ece9eab653f46a716e8d3a0927fb74bec4819e8",
      "evidence": "docs/evidence/M0/PLAN027-H691-SOURCE6ECE-ORIGINAL-NORMAL-30PCT-FRC-20261101.json"
    },
    {
      "platform": "Win signed NPF/Wintun ↔ Linux WSL2 original Go TLS/Rust",
      "scope": "H695 SOURCE6ece real Normal 5% Windows F862406648 R33247365 C218235 R/F3.855% R/total3.711%; 15% F431285752 R26033813 C244907 R/F6.036% R/total5.690%. Both Stop; no Linux F/R/C.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "6ece9eab653f46a716e8d3a0927fb74bec4819e8",
      "evidence": "docs/evidence/M0/PLAN027-H693-SOURCE6ECE-REAL-5-15-FIXED30-GAME4OFF-20261101.json"
    },
    {
      "platform": "Ubuntu24.04 x86_64 independent owned Linux netns real original Go TLS+Rust M4",
      "scope": "H820 SOURCE f5e8 same VM 10M each/250ms/0pct tc/60s OFF→ON, both first100pct p99 250.5ms, CPU client4.73→5.02 server4.73→5 … top both PASS; cost observation only, no general speedup/regression inference",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "f5e8f30fa4a5052c9797bbd15b385ec5cfc5d2c3",
      "evidence": "docs/evidence/M0/PLAN027-H820-FROZEN-F5-R-ONOFF-AND-N-OFF30-20261102.json"
    },
    {
      "platform": "Ubuntu24.04 x86_64 original Go TLS+Rust M4 real dual netns",
      "scope": "H820 N independent same binary SOURCE f5e8 with fixture SOURCE061ba; 10M each/250ms/30% real tc/60s repair OFF, first0.700 … , R0 both, CPU2.04s each, both Stop PASS; cannot show ON recovery improvement",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "f5e8f30fa4a5052c9797bbd15b385ec5cfc5d2c3",
      "evidence": "docs/evidence/M0/PLAN027-H820-FROZEN-F5-R-ONOFF-AND-N-OFF30-20261102.json"
    },
    {
      "platform": "Ubuntu24.04 original Go TLS Rust M4, Game2FEC6 dual netns",
      "source_sha": "f5e8f30fa4a5052c9797bbd15b385ec5cfc5d2c3",
      "status": "FUNCTIONAL_PASS",
      "scope": "H822 source-frozen 10Mbps each/250ms/30pct tc/60s Game2FEC6 outer DATA OFF. First 100pct both p99 258.7ms, parity120539/120572, native R0, netem drops117544/117607, CPU8.24s each, Stop/clean PASS. NOT ON/Windows/integrated.",
      "evidence": "docs/evidence/M0/PLAN027-H822-FROZEN-F5-GAME2FEC6-OUTER-OFF30-20261102.json"
    },
    {
      "platform": "Windows2025 signed NPF/Wintun + Linux WSL2 original Go TLS/Rust",
      "scope": "H884 source9fbb Normal 10M/250ms/30%60s sameVM OFF/ON both Stop; ON Win F86.377MB R7.616MB C0.151MB, R/F8.8174%, first Win …  ON3.7031 vs OFF4.0625s no speedup attribution; true kernel losses different.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "9fbb51e57a6183091b91516760c68c73c837934e",
      "evidence": "docs/evidence/M0/PLAN027-H888-H884-H886-SOURCE-RESULTS-20261102.json"
    },
    {
      "platform": "Windows2025 signed NPF/Wintun ↔ Ubuntu WSL2 Linux original Go TLS/Rust",
      "scope": "H890 SOURCEd499 10Mbps/dir,25ms/dir,0% loss, genuine Normal outer ON effective both1 for300s offered, first100% each, UDP … d Stop PASS. Damaged 300s, full bilateral F/R/C and one-way p99 NOT_MEASURED.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "d4990f8c97b734bed546f99300b7d590e65a5e05",
      "evidence": "docs/evidence/M0/PLAN027-H890-SOURCED499-NORMAL-ON-300S-NATIVE-PASS-20261102.json"
    },
    {
      "platform": "Windows2025 signed NPF/Wintun + Linux WSL2 original TLS/Rust",
      "scope": "H920 scoped closeout: current source Normal100M sameVM OFF/ON CPU16.4062/19.2188s, real Auto ON240/Normal ON300/Fixed6 OFF50/Game4FEC OFF20; full detail/limits in linked evidence, no new test.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "6693910f879f9e55e77dd823c1b05d8942321929",
      "evidence": "docs/evidence/M0/PLAN027-H920-SCOPED-CLOSEOUT-20261102.json"
    },
    {
      "platform": "linux/x86_64 original Go TLS/Rust native raw/TUN",
      "scope": "H1263 native real180s: Game2 Off outer ON 5% loss genuine frozen PN/SEQ repeat1082 each side; Normal0 R0, Fixed630% M2 R>0; no inner credit; Fixed6 backpressure unresolved.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "8ddab1219132f6206c53fca501fc972fcb5ca11b",
      "evidence": "docs/evidence/M0/PLAN028-H1263-SOURCE8DDA-GAME2-OFF-OUTER-FIXED30-180S-20261106.json"
    },
    {
      "platform": "native Linux x86_64/aarch64 original Go TLS+Rust Game2/Game4 client and server",
      "scope": "H2186 one original Game2+flows and one Game4 FEC off immediate+flows per ISA with --outer-repair off, actual Rust native s … le Game padding remains functional, NOT loss-repair or ON-vs-OFF performance.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "e174235872d32cca69bf921fb59904f9bcaee889",
      "evidence": "docs/evidence/M0/PLAN029-H2186-LINUX-X86-ARM64-EIGHT-CROSSPLATFORM-NATIVE-PASS-20261118.json"
    },
    {
      "platform": "Linux original GoTLS/Rust Game2/4",
      "scope": "SOURCE91170 real dual netem: Game2 5% R/F 2.415/2.356%; 30% 8.918/8.914%; Game4 OFF30% 8.909/8.908%; Windows/CPU open.",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "91170a8ff92de8c47f46bbaae1543eaddce2a360",
      "evidence": "https://github.com/lly8666/wbd-next/actions/runs/45170955001"
    },
    {
      "platform": "Linux Ubuntu24.04 x86_64 original Go TLS/Rust native dual netns",
      "scope": "最终未插桩 SOURCE9d2a323：Game2 OFF0/5/30、Game4 OFF0/5/30、Game4 fixed FEC30 共七场，双端真实 netem F/R、首次业务、Stop/清理通过；本项不覆盖 Windows 最终 SOURCE。",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "9d2a3230a84b1581e1f7abbf7f3d0d4fccfea347",
      "evidence": "https://github.com/lly8666/wbd-next/actions/runs/45209632283"
    },
    {
      "platform": "Windows2025 signed NPF/Wintun ↔ Linux WSL2 original GoTLS/Rust",
      "scope": "历史两个冻结 SOURCE 下的 Game2 OFF5/30、Game4 fixed FEC30 与 Game4 OFF0/5/30、Game2 fixedFEC30 七场真实原生业务/Stop PASS；不能移植为最终 9d2a323 Windows 原生 CPU 或全模式完整资格。",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "8dbda7d425ec3e5322f79729b5c5a285d323416d",
      "evidence": "docs/evidence/M0/20261124-M0-OUTER-OPPORTUNISTIC-V3-SCOPED-CLOSEOUT.json"
    },
    {
      "platform": "Original source Linux Game4 fixed FEC high loss CPU",
      "scope": "最终基线下 v3 空 wake 剪枝相对旧版两组相反顺序源锁 ABBA 双端约1.7–2.35% CPU 改善；功能 R/F≈8.9%/首次交付≈10Mbps/Stop保持；绝非跨 runner CPU 数因果比较。",
      "status": "PERFORMANCE_PASS",
      "source_sha": "9d2a3230a84b1581e1f7abbf7f3d0d4fccfea347",
      "evidence": "https://github.com/lly8666/wbd-next/actions/runs/45207945974"
    },
    {
      "platform": "Windows2025 signed native final-source plus physical WAN",
      "scope": "最终 9d2a323 Windows 原生 CPU/完整档位，以及真实物理 WAN 容量和对端逐 PN 丢包关联尚未重新证明；本次收口不等于全部平台与性能正式资格。",
      "status": "NOT_RUN",
      "source_sha": "9d2a3230a84b1581e1f7abbf7f3d0d4fccfea347",
      "evidence": "docs/evidence/M0/20261124-M0-OUTER-OPPORTUNISTIC-V3-SCOPED-CLOSEOUT.json"
    }
  ],
  "limitations": [
    "Legacy initial unconnected M2 candidate was later integrated; latest actual qualification remains SOURCE-specific.",
    "FEC修复/多lane副本不计入outer DATA重传；pre-netem DATA统计不能除post-netem线路字节。",
    "SOURCE fcf33b14；旧结果不推广HEAD，其余未测。",
    "H920 PLAN027 scope only; historic FAIL retained. CPU speedup/Game F-R-C/p99 unmeasured; Windows GUI/physical NOT_RUN.",
    "H1263 x86 Game2Off 5%两端各1082次冻结PN/SEQ复制；Fixed6 30% S2C异常仍未解。",
    "H1274 ARM64三组30min与Game复制record字节计数SOURCE限定测试中；R/(F+R)不含控制C。",
    "2026-11-24 M0 用户授权范围限定集成收口：最新 Linux 双端原生已验，Windows 最终共享 ReceiptState 源未做原生 CPU ABBA，物理 WAN /完整弱网档位仍独立开放；历史 Windows 签名 native PASS 均绑定较早 SOURCE。",
    "Win v5 MTU: native unit and wire controls pass (48111825378). Fixed/Auto parity tail ACK bound is copy-only; separate Win unit gate.",
    "H2829 same historical H2813 product GE0 jitter ON/OFF diagnostic only; default ON, sampling and 9% pace/10% line-byte cap unchanged by explicit user instruction. No product outer policy change. Actual arrival vs re-send attribution pending H2830."
  ],
  "promotion": null
}

```
