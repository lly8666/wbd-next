# RouterOS container compatibility preflight (2026-12-24)

User asked to research the old RouterOS branch and continue on the latest experiment. Old branch 34820438a495af7fadba92dcc7e4401278c23850; latest P1 source branch at start 2223aa5d0873684dca1a125d752a22e48e50a594. Actual current unchanged native binary source 95e0d8f41a1a7edcf6f7970c91f9daed293b248f (subsequent changes are tests/workflows/docs).

## Prior evidence, not a current compatibility assertion

Old 7.24.7 CHR x86 Normal routed/DNAT recorded real functional pass; nft TPROXY failed before a client. Old fixed lab entry hardcodes addresses, fixtures and old backend behavior; it must not be used as an installation image. Existing lab recorded missing proc CC and fq/BBR; neither proves current RouterOS device capabilities. Official [RouterOS container manual](https://help.mikrotik.com/docs/spaces/ROS/pages/84901929/Container): container support depends on device architecture/package/storage and local device-mode approval. Native current artifacts are x86_64/aarch64, not arm32.

Latest artifact archive hashes verified for x86_64 17776000174 and aarch64 17775153819; both contain unchanged native ELF server and library, x86-64/AArch64 respectively. ELF version requirements: Go executable GLIBC_2.34, library GLIBC_2.39. Ubuntu 24.04 runtime is the matching ABI; older glibc 2.31 is not sufficient for these particular P1 binaries. x86 management help executed on local GLIBC_2.41. Local read-only config check cannot enumerate interface state due this sandbox's netlink permission error; no service opened.

## Narrow scope

Use the same original native binaries in an **ordinary container preflight**, never start the production server. Test only ELF/manifest identity, loader, management help and config validation with temporary local generated certificates; query proc/TUN-node visibility without changing anything; ordinary process lifecycle in disposable CHR. Native transport, authentication, FEC, forwarding, firewall, packet handling and user hardware untouched. No operational image or production installation delivered from this evidence.

Current managed serve --config avoids systemd but requires its own normal /proc/sys/net/ipv4/ip_forward readback and existing networking resources. Missing or unavailable capability is a reported result, not authorization to bypass an OS restriction. Present TUN node is not proof of functioning TUN. BBR/fq/real transport and ARM64 physical RouterOS remain NOT_RUN.

Initial qualification pending. No new server compatibility claim prior to evidence.
