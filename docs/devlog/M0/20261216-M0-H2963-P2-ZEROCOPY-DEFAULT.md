# H2963 — user-selected P2 and AF_XDP automatic capability

User grants write access on registered experiment/m0-dual-rust-tcp PR80, requests P2 defaults across applicable endpoints and modes, AF_XDP zero-copy when supported with automatic COPY otherwise, and historical TUN GSO/GRO audit. Parent 1f0976caa5b5ee0c5564772c0a4a401f33b822c5; main 2b6eed3 observed; H2962 GUI run49738045988 completed cancelled (six modes previously passed; Fixed WSL import not completed), no duplicate dispatch or package qualification claim. H2953/H2960 frozen prior results unchanged.

P2 Normal Fixed/Auto default depth2, existing explicit laboratory 0/1 retained, Linux any first stream revision uses selected depth, existing Windows native attach common selector. Game2/4 Fixed uses same Fec2Owner two source blocks per class, two independently credited logical parity flights, shared ready-only four-row SIMD quantum and existing per-lane copies, no extra owner or timer; historical Game single-flight tests explicitly keep their baseline, new two-flight exact recovery test. FEC OFF unchanged. This does not change FEC grades, wire, outer repair, TLS or carrier ordering. Game is not the single-lane mixed M4 row scheduler; its logical copy receipts remain authoritative.

Linux routed L4 TX-only now binds XDP_USE_NEED_WAKEUP without forcing COPY/ZEROCOPY. Linux kernel automatically tries zero-copy then COPY; XDP_OPTIONS actual bit is reported, same UMEM and completion reuse, no userspace fallback carrier, no extra control path. See https://docs.kernel.org/networking/af_xdp.html. H2800 veth explicit zero-copy unsupported; real NIC support unverified.

TUN audit: H2586/H2590 selected client ready-only GSO to local OS; current r0/go_overlay/internal/v4productcli/linux.go openTun explicitly TUNSETOFFLOAD=0 and rx_gso=0, linux_tun_sink.rs rejects GSO/checksum-partial reads. This is deliberate ABI scope, not a lost switch. No evidence of completed and then accidentally disabled full bidirectional GSO/GRO; no change in this batch.

One exact-source workflow: dual ISA and Windows native build, 14 Linux and 7 Windows/WSL existing functional modes, no P2 env opt-in, real source and repair Stop receipts required for FEC modes, absence for Off, actual XDP_OPTIONS and existing completion/Stop. Scoped functional, not performance or physical qualification; physical zero-copy NOT_RUN. No main merge, no deployment, no changes to outer TCP-like/TLS-like/TLS1.3/MTU/outer repair.

```feature-impact
{"kind":"updated","ids":["dual-rust-tcp","fec-fixed","fec-auto","game-fixed-fec","linux-raw-tun","windows-native-transport"],"reason":"User-selected native P2 defaults and kernel-selected AF_XDP TX zero-copy/COPY; exact new source functional qualification pending."}
```
