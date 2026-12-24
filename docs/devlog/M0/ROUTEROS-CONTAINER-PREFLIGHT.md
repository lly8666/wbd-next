# RouterOS container compatibility preflight (2026-12-24)

User asked to research the old RouterOS branch and continue on the latest experiment. Old branch 34820438a495af7fadba92dcc7e4401278c23850; latest P1 source branch at start 2223aa5d0873684dca1a125d752a22e48e50a594. Actual current unchanged native binary source 95e0d8f41a1a7edcf6f7970c91f9daed293b248f (subsequent changes are tests/workflows/docs).

## Prior evidence, not a current compatibility assertion

Old 7.24.7 CHR x86 Normal routed/DNAT recorded real functional pass; nft TPROXY failed before a client. Later old run 45779286105 recorded six DNAT modes and opt-in CUBIC REDIRECT functional pass with legacy TPROXY failure; 45783511983 was an independent GVisor reference sidecar, short finite business only, not native Rust BBR or performance proof. Old fixed lab entry hardcodes addresses, fixtures and old backend behavior; it must not be used as an installation image. Existing lab recorded missing proc CC and fq/BBR; neither proves current RouterOS device capabilities. Official [RouterOS container manual](https://help.mikrotik.com/docs/spaces/ROS/pages/84901929/Container): container support depends on device architecture/package/storage and local device-mode approval. Native current artifacts are x86_64/aarch64, not arm32.

Latest artifact archive hashes verified for x86_64 17776000174 and aarch64 17775153819; both contain unchanged native ELF server and library, x86-64/AArch64 respectively. ELF version requirements: Go executable GLIBC_2.34, library GLIBC_2.39. Ubuntu 24.04 runtime is the matching ABI; older glibc 2.31 is not sufficient for these particular P1 binaries. x86 management help executed on local GLIBC_2.41. Local read-only config check cannot enumerate interface state due this sandbox's netlink permission error; no service opened.

## Narrow scope

Use the same original native binaries in an **ordinary container preflight**, never start the production server. Test only ELF/manifest identity, loader, management help and config validation with temporary local generated certificates; query proc/TUN-node visibility without changing anything; ordinary process lifecycle in disposable CHR. Native transport, authentication, FEC, forwarding, firewall, packet handling and user hardware untouched. No operational image or production installation delivered from this evidence.

Current managed serve --config avoids systemd but requires its own normal /proc/sys/net/ipv4/ip_forward readback and existing networking resources. Missing or unavailable capability is a reported result, not authorization to bypass an OS restriction. Present TUN node is not proof of functioning TUN. BBR/fq/real transport and ARM64 physical RouterOS remain NOT_RUN.

## Results

- First Action 51623854683 both architecture images built, failed the evidence-only base-image inspect because BuildKit did not retain the base tag in the Docker local image store; no initial configuration test. Corrected to inspect the actual built qualification image and capture the resolved base in build logs.
- Final [Action 51624020768](https://github.com/lly8666/wbd-next/actions/runs/51624020768), source a0b08e20971dd84a401369a21676408f7a3e4b16, both jobs SUCCESS. x86 job 159566672585; ARM64 job 159566672957. Native x86_64 and aarch64 original server binary both successfully executed management help and real configuration validation using Ubuntu 24.04/glibc 2.39, network none, capabilities removed. No actual network service.
- x86 genuine isolated RouterOS CHR 7.24.7 long-term free license, kernel 5.6.3-64: imported image, glibc 2.39, original exact binary identity, management help and configuration check passed. Readonly ip_forward=1; /dev/net/tun character node PRESENT; congestion-control proc entry UNREADABLE. Container received SIGTERM, exited 0, and RouterOS reported STOPPED. Thus the earlier possible ip_forward read failure is not observed on this exact CHR configuration, but TUN actual operation and live transport remain unmeasured. No physical arm64 RouterOS claim.
- Independent evidence archives verified SHA256/ZIP CRC: x86 17784236613 fa9d7fccb0bf5b83d316917018700b7e0e0b400896ae5a432d746183f989ffa5; ARM64 17783752696 c57fb67bf4a577aa28d6ce7b17e13c24abe116d7aeec71c5cd357522f5bab796. Result is CONFIG_CONTAINER_FOREGROUND_QUALIFICATION only, not runnable WBD product adaptation, traffic, CPU or throughput qualification. There is no released ROS deployment image.

