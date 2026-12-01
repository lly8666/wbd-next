# H2683 previous complete feature card snapshot

Source 05f50fd73747486060049039a77d0b7d8f2ee90c; archived verbatim to keep bounded active card. All evidence and limitations remain historical.

```json
{
  "schema_version": 1,
  "id": "dual-rust-tcp",
  "name": "Dual native Rust TCP",
  "summary": "H2682 Fixed up/down scoped hosted platform comparable; Normal OFF extreme-loss incomplete remains open. H2683 Game2/Game4 OFF/Maximum single TCP up/down paired platform grid pending.",
  "owner": "M0",
  "stage": "experimental",
  "development_branch": "experiment/m0-dual-rust-tcp",
  "available_on": [
    "experiment/m0-dual-rust-tcp"
  ],
  "defaults": {
    "--dual-rust-tcp": "true; mandatory Game; existing false only explicit non-Game comparison",
    "middle-cc": "BBR1; initial 600Mbps model seed; 500Mbps native pacing ceiling per Middle flow",
    "local-cc": "CUBIC",
    "linux-parity": "on; bounded pacing quantum32; 64MiB maximum buffers; 128KiB adjacent relay credit; native feedback mode0 both Middle endpoints (existing service lab override); both Linux endpoints bounded ingress-first",
    "middle-ack": "Linux ACK2, SACK compression, SACK preflush/no-reregister; Middle old SACK exception; H2661 experimental old DATA in-current-window exception bounded by existing RTO age and 1s, no TS.Recent or old window update",
    "native-M4": "Normal/Fixed/Auto actual attempt and train8 EDT; Game same-turn logical-ID first copied attempt, no credit for stagger/parity copies",
    "local-ready-GSO": "client on, no join required",
    "--tun-fq-maxrate-mbps": "0"
  },
  "usage": {
    "cli": "Linux client auto-IP, server verified lease routing. Default Rust TCP in Normal/fec-fixed/fec-auto/game2/game4 and shared server; no --dual-rust-tcp flag needed. Existing false only explicit historical non-Game comparisons.",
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
    "docs/evidence/M0/20261130-H2647-DUPLEX-PROFILE-RESULT.json",
    "docs/devlog/M0/20261130-M0-H2648-DUPLEX-ACCEPTANCE-AND-SCREENS.md",
    "docs/evidence/M0/20261130-H2648-PROFILE-SCREEN-RESULT.json",
    "docs/devlog/M0/20261130-M0-H2649-SYMMETRIC-BACKPRESSURE.md",
    "docs/evidence/M0/20261130-H2650-SCOPED-RESULT.json",
    "docs/devlog/M0/20261130-M0-H2651-PLATFORM-AB.md",
    "docs/evidence/M0/20261130-H2652-NORMAL3-RECEIPT-RESULT.json",
    "docs/devlog/M0/20261130-M0-H2653-ORIGIN-READY-SYSCALL.md",
    "docs/evidence/M0/20261201-H2658-H2659-DELIVERY-RESULT.json",
    "docs/evidence/M0/20261201-H2660-DATA-PAWS-RESULT.json",
    "docs/devlog/M0/20261201-M0-H2661-MIDDLE-DATA-PAWS.md",
    "docs/devlog/M0/20261201-M0-H2662-PAWS-TEST-FIXTURE.md",
    "docs/evidence/M0/20261201-H2662-ARM-PAWS-RESULT.json",
    "docs/devlog/M0/20261201-M0-H2663-WINDOWS-PAWS-QUALIFICATION.md",
    "docs/evidence/M0/20261201-H2663-WINDOWS-PAWS-RESULT.json",
    "docs/devlog/M0/20261201-M0-H2664-BBR1-SAVED-WINDOW-INTERNET.md",
    "docs/evidence/M0/20261201-H2665-FEC-OWNED-BASELINE.json",
    "docs/devlog/M0/20261201-M0-H2665-FEC-OWNED-DELIVERY.md",
    "docs/evidence/M0/20261201-H2668-H2669-LOG-RECEIPT.json",
    "docs/devlog/M0/20261201-M0-H2670-GAME-LOCAL-READY-ACCEPTANCE.md",
    "docs/evidence/M0/20261201-H2668-WINDOWS-NATIVE-ZIP-REVIEW.json",
    "docs/devlog/M0/20261201-M0-H2671-WINDOWS-NORMAL-RX-READY.md",
    "docs/evidence/M0/20261201-H2671-WINDOWS-NORMAL-RX-RESULT.json",
    "docs/devlog/M0/20261201-M0-H2672-BBR-STARTUP-CONSERVATION.md",
    "docs/evidence/M0/20261201-H2673-H2674-FROZEN-BBR-RESULT.json",
    "docs/devlog/M0/20261201-M0-H2675-WINDOWS-MAILBOX-ALLOCATION.md",
    "docs/evidence/M0/20261201-H2674-FEC-DOWNLINK-PARITY-REVIEW.json",
    "docs/devlog/M0/20261201-M0-H2676-FEC-MAXIMUM-DOWNLINK-CREDIT.md",
    "docs/evidence/M0/20261201-H2675-H2676-REVIEW.json",
    "docs/devlog/M0/20261201-M0-H2677-WINDOWS-RECEIPT-AND-RESTORE.md",
    "docs/evidence/M0/20261201-H2677-WINDOWS-RESTORE-RESULT.json",
    "docs/devlog/M0/20261201-M0-H2678-WINXDP-PARITY-BATCH.md",
    "docs/evidence/M0/20261201-H2678-WINXDP-PARITY-BATCH-RESULT.json",
    "docs/devlog/M0/20261201-M0-H2679-FIXED-CLIENT-PLATFORM.md",
    "docs/evidence/M0/20261201-H2679-FIXED-CLIENT-PLATFORM-RESULT.json",
    "docs/devlog/M0/20261201-M0-H2680-FIXED-PLATFORM-REPLICAS.md",
    "docs/evidence/M0/20261202-H2681-FIXED-PLATFORM-GRID-RESULT.json",
    "docs/devlog/M0/20261202-M0-H2682-WINDOWS-UPLOAD-NORMAL-DOWN.md",
    "docs/evidence/M0/20261202-H2682-CLIENT-PLATFORM-GRID-RESULT.json",
    "docs/devlog/M0/20261202-M0-H2683-GAME-PLATFORM-GRID.md"
  ],
  "verification": [
    {
      "platform": "linux/x86_64",
      "scope": "5536d9c original/parity and GSO+server ingress-first scoped native Normal",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "5536d9c16fa650e9bcc2d477b20d437517a11cd2",
      "evidence": "https://github.com/lly8666/wbd-next/actions/runs/45936754713"
    },
    {
      "platform": "linux/aarch64",
      "scope": "5536d9c original/parity and GSO+server ingress-first scoped native Normal",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "5536d9c16fa650e9bcc2d477b20d437517a11cd2",
      "evidence": "https://github.com/lly8666/wbd-next/actions/runs/45936754713"
    },
    {
      "platform": "linux/x86_64",
      "scope": "Exact native 347 core and three original paired Normal profiles",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "a153b50052e739b30ec8ec31e727189caec3d199",
      "evidence": "https://github.com/lly8666/wbd-next/actions/runs/45963914340"
    },
    {
      "platform": "linux/aarch64",
      "scope": "Exact native 347 core and three original paired Normal profiles",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "a153b50052e739b30ec8ec31e727189caec3d199",
      "evidence": "https://github.com/lly8666/wbd-next/actions/runs/45963914340"
    },
    {
      "platform": "linux/aarch64",
      "scope": "Same-host controlled 8 exact192MiB/EOF/SHA256 cases; six paired zero observed Middle retrans/DSACK/timeouts",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "a153b50052e739b30ec8ec31e727189caec3d199",
      "evidence": "https://github.com/lly8666/wbd-next/actions/runs/45963914340"
    },
    {
      "platform": "Linux native x86_64/aarch64",
      "scope": "H2593 Normal/Fixed6/Auto 120s 200ms each way 0 actual netem drops, 9 candidate cases including failed SYN and three same-host A/B; UDP zero, no 10ms empty bin, TCP hash/EOF, owned Stop",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "f3cbdccc9b66d3df109d0374fa2be85946b873ea",
      "evidence": "docs/evidence/M0/20261129-H2593-NORMAL-LANE-200MS-ACCEPTANCE-RESULT.json"
    },
    {
      "platform": "Windows x86_64 hosted WinXDP + WSL Linux server",
      "scope": "Normal all-tunnel 0/1/3/5% direct cross-platform pairs, 180s, 1460/1160 MTU, actual bytes/hash/EOF/Stop; not physical or formal CPU qualification",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "2029c51ad2bf911e980dba22c3c092080925c00d",
      "evidence": "docs/evidence/M0/20261130-H2612-WINDOWS-NORMAL-STAGE-ACCEPTANCE.json"
    },
    {
      "platform": "Windows x86_64 hosted WinXDP + WSL Linux x86_64",
      "scope": "H2644 candidate nine paired clean/weak profiles, 18 exact business legs, joined Stop, both Middle cap62500000 and PAWS ON; native builds plus verified ZIP digests; performance partial",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "15dd9603e7851d7f7a7c765dd9a00ce89c6b40a8",
      "evidence": "docs/evidence/M0/20261130-H2647-DUPLEX-PROFILE-RESULT.json"
    },
    {
      "platform": "Windows x86_64 WinXDP + WSL2 native Linux x86_64",
      "scope": "H2651 four platform scenarios complete crossed real bytes/hash/EOF/Stop after single frozen Normal3 retry; distinct path topologies, performance open",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "fd281b47a559b637ab759a36008e629961b632b3",
      "evidence": "docs/evidence/M0/20261130-H2652-NORMAL3-RECEIPT-RESULT.json"
    },
    {
      "platform": "linux/aarch64",
      "scope": "H2660 Normal and Fixed5 native diagnostic, four exact business legs, 36 Fixed novel DATA PAWS rejects matched original copied M4 and later retransmission retention; not performance promotion",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "984d7bf069eca1c7ffad059f9fd1717a3263b2d1",
      "evidence": "docs/evidence/M0/20261201-H2660-DATA-PAWS-RESULT.json"
    },
    {
      "platform": "linux/aarch64",
      "scope": "H2662 native 383 core passes, six same-runner scenes and 20 exact business legs, zero candidate weak nonpure PAWS rejects; scoped mechanism pass and Fixed repeat improvement, Normal download regression not performance promotion",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "cc8b8f6b2a57f900b3e5800adb983eddec25e8eb",
      "evidence": "docs/evidence/M0/20261201-H2662-ARM-PAWS-RESULT.json"
    },
    {
      "platform": "Windows x86_64 hosted WinXDP + WSL2 Linux peer",
      "scope": "H2663 eight paired Normal/Fixed 0/5% single direction, sixteen exact legs, receiver other PAWS zero and all weak retrans ratios lower; Fixed upload ingress worsens, not performance promotion",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "22180086758e8629e826b4876a3f7f4e4e9d828b",
      "evidence": "docs/evidence/M0/20261201-H2663-WINDOWS-PAWS-RESULT.json"
    },
    {
      "platform": "Windows x86_64 hosted WinXDP + WSL2 Linux peer",
      "scope": "H2677 exact BCCB Fixed GE10 four exact bytes/hash/EOF/Stop; corrected peer drain; CPU gate SKIPPED_CPU; functional only",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "96f2281038f6bc72196c3da63030c767248ead40",
      "evidence": "docs/evidence/M0/20261201-H2677-WINDOWS-RESTORE-RESULT.json"
    },
    {
      "platform": "Hosted Windows WinXDP / WSL x86_64 Linux",
      "scope": "H2679 4/4 exact Fixed Maximum download payload/hash/EOF/Stop; same-host clean/GE3 diagnostic, CPU gate SKIPPED_CPU",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "ac3899cf471c91ebea5ef001e5d7dab7c732c0f9",
      "evidence": "docs/evidence/M0/20261201-H2679-FIXED-CLIENT-PLATFORM-RESULT.json"
    },
    {
      "platform": "Hosted Windows WinXDP / WSL native x86_64",
      "scope": "H2681 8/10 available Fixed Maximum platform pairs, 16 exact bytes/hash/EOF/Stop; two missing job receipts, all CPU gate SKIPPED_CPU",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "cb7d35ffb4f062ab32cd6a746626b04edf37768b",
      "evidence": "docs/evidence/M0/20261202-H2681-FIXED-PLATFORM-GRID-RESULT.json"
    },
    {
      "platform": "Hosted Windows WinXDP / WSL native x86_64",
      "scope": "H2682 Fixed upload 10/10 and Fixed download 4/4 exact paired platform cases; Normal partial, 43/48 exact overall; no physical qualification",
      "status": "FUNCTIONAL_PASS",
      "source_sha": "ccefe9aaf050055440713d1c37af9a44cc7cf7f4",
      "evidence": "docs/evidence/M0/20261202-H2682-CLIENT-PLATFORM-GRID-RESULT.json"
    }
  ],
  "limitations": [
    "H2647 exact H2644 functional 18/18, clean Normal upload 461–467M with zero ingress/retrans but CPU/GiB increases; weak Normal improves, Fixed upload remains severe, Fixed down regresses throughput, Game4 Max down 15.32M at outer174.65M; full W3/L2/physical unverified.",
    "H2649 unverified; same-host WinXDP/WSL and Linux native namespace matrices planned, not physical path qualification. H2648 quantum8 and ACK4 not promoted; H2637 mode2 negative at uncapped load retained. Actual Windows and Linux driver timing is not identical.",
    "H2649 sampled clean uploads regress on Win and Linux despite zero ingress/retrans; mode2 default removed as candidate, causality not isolated. Platform A/B uses Windows WinXDP vs actual Linux x86_64 WSL2 native namespace carrier, same physical hosted machine and same server binary but distinct carrier topology, not pure OS-only causal test or native physical Internet.",
    "H2652 Normal3 exact Win70.47/58.83 vs WSL Linux56.13/52.66; ingress and retrans remain high. H2653 only removes redundant connected-origin SO_ERROR check on ordinary epoll readiness, candidate performance unverified; not a proven full ingress fix.",
    "H2661 candidate 381c5c8 unverified; ARM 5% repeat and clean controls in flight, Windows independent validation pending. SOURCE governance failed because declared feature card was not updated in SOURCE; this subsequent documentation-only commit corrects catalog, does not rewrite SOURCE or duplicate in-flight business jobs.",
    "H2661 ARM run46564282032 failed regression wire.len()>=3 before any business case. Other new boundary/local PAWS test passed. H2662 fixes only test buffers and feature catalog in same SOURCE; product candidate unchanged, no performance result yet.",
    "H2662 no overall performance promotion: Normal5 down 67.31→33.91M despite retrans8.95→5.03%; all ARM same visible CPU part0xd49 4 cores, not physical qualification. H2663 Windows build/fixture/docs-only source qualification on frozen H2658 baseline; same product code as H2662, different build SOURCE. H2662 governance still fails feature catalog test origin/main not valid; do not waive.",
    "H2663 Win Fixed5 upload234.05→270.30M, retrans2.477→1.796%, but client ingress50659→101840, server17163→72786; no general performance promotion. H2664 BBR1 shared save/restore window correction candidate, ARM Normal5 repeat and Fixed GE correlated 10/20% both directions pending.",
    "H2665 Windows comparison vs H2663 includes inherited H2664 BBR saved-window candidate (ARM result pending) plus owned FEC handoff; not isolated ownership performance proof. Win Fixed download low throughput with ingress0 and high server CPU; upload ingress remains open. No overall promotion.",
    "H2668/H2669 log receipt only; frozen Linux Game outer CPU/GiB not worse than matching Normal/Fixed at actual differing outer rates. Game4 OFF upload Shared-TUN full, Game2 OFF download Middle ingress full remain. H2670 same-mode native comparison pending; not main or physical qualification.",
    "H2671 Windows-only candidate native A/B pending; download BBR actual supply still open; no claim RX grouping fixes weak throughput or severe Fixed upload. H2670 ARM independent run retained.",
    "H2672 candidate does not count existing packet-conservation rounds as Startup plateau; Linux/Windows native tests pending. No claim causal explanation or performance promotion; H2670/H2671 product paths restored.",
    "H2675 Windows mailbox candidate not yet qualified; shared BBR1 restored to H2668. Fixed upload ingress and Normal weak supply remain open, GE10 Fixed download ~90–97M, not physical qualification.",
    "H2676 not qualified; old Maximum 23+8+1 M4 credit mismatch addressed experimentally. FEC RX horizon and low BBR sender supply unresolved; no physical qualification.",
    "H2677 H2675/H2676 independent ZIP review: 39/40 bilateral EOF, one H2676 C GE10 reverse origin timeout while fixture stopped Win before peer receipt; no product FIN root cause established. Both candidates withdrawn. Corrected fixture/restore unverified; no physical qualification.",
    "H2678 Windows native parity batch candidate not verified; H2677 restoration functional only, Xeon6973P-C CPU gate ineligible for high-performance qualification. Original FEC download supply/ingress issue remains open.",
    "H2678 native statistic test FAIL, real workload NOT_RUN; candidate withdrawn. H2679 same-host Fixed download comparison diagnostic only, no physical qualification.",
    "H2680 broader user-authorized paired loss matrix pending; H2679 one pair per tier on EPYC9V74, differing client topology, not physical or general performance qualification.",
    "H2681 partial grid, clean and GE10 replica2 job logs unavailable/ZIP absent; no full grid or physical qualification. H2682 pending.",
    "H2682 Normal high-loss open: both 20% pairs incomplete, Linux 10% replica2 incomplete; no general Normal performance promotion. H2683 Game static TCP platform matrix pending; UDP/rotation not qualified."
  ],
  "promotion": null
}

```
