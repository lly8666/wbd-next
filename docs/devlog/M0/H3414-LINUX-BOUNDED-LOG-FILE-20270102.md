# H3414 Linux optional bounded output log (2027-01-02)

User selected explicit Linux two-end log-file rotation. Add exactly one optional bare client/server flag `--log-file PATH`. Current and `PATH.previous` are each capped at 4 MiB; retain recent tail on selecting an existing oversize owned file. Existing Go stdout/stderr and native Rust stdout/stderr enter one blocking event-driven pipe and one sequential log writer. Rotate before ordinary log-line/chunk append; no compression, polling, extra process, per-packet FFI or data-plane change. One distinct owned file path per process; do not also redirect shell output to that same file. Default output is unchanged. Android and Windows remain unchanged. Log sink errors do not hold native data-plane or Stop; drain normal final receipts before restored descriptors.

Managed systemd remains on the existing journal default; administrators can configure system journal `SystemMaxUse=` and `RuntimeMaxUse=`; a modern named journal namespace can apply an independent policy, but the installer deliberately does not change global host journal policy. See [journald.conf](https://www.freedesktop.org/software/systemd/man/latest/journald.conf.html) and [systemd.exec](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html).

Qualification design: actual same-source native Linux Go tests exercise strict caps, old tail and process descriptor capture/restore; actual x86_64/ARM64 native app flow uses both explicit log files with pre-existing oversized logs, original authenticated TLS/cipher, actual application hash/TCP/UDP, real Rust and Go output, retained previous tail and owned Stop. Reuse the existing H3411 native bundle build, which independently retains no-log-file ordinary functionality qualification. No CPU equivalence claim from the functional smoke.

```feature-impact
{"kind":"updated","ids":["linux-bounded-log-file"],"reason":"One optional Linux-native client/server CLI file sink with a 4 MiB + 4 MiB hard rolling cap; default stdout/stderr and systemd unchanged."}
```

## Actual result (2027-01-02)

Exact product SOURCE `00c5b8f6992e0a9aecb5b58eeebc837a31bc4277`. [Native build and real log test Action 53269927758](https://github.com/lly8666/wbd-next/actions/runs/53269927758) completed **success**: 2/2 native production builds with tagged Go units, 2/2 actual double-end log mode and 2/2 default-output H3411 regression jobs (4 cases per ISA).

- Both actual x86_64 and ARM64 client/server start with pre-existing 4 MiB + 512 B logs, selected tail marker retained in previous, both files verified ≤4 MiB on ready and final owned Stop. Final previous bytes exactly 4,194,304 on four processes; current x86 client/server 14,331/12,927 bytes, ARM 14,385/13,027 bytes. Go logger and direct native Rust owner markers reside in each selected file, not console. Both client and server exit0/TUN removed/reader joined, no drain timeout.
- Real app hash/UDP/TCP exchange and pressure completed: TCP download 1,079.64M/1,719.98M (x86/ARM), UDP upload 99.48M both, 800/800 voice echoes per ISA. Not a cross-runner or same-runner CPU parity comparison.
- Existing default configuration tests, governance and H3401 units also pass. Auto-triggered Windows/Android build jobs pass; at archive check Android auto stopped before product at `adb root: unable to connect for root: closed` (environment); Windows normal WSL import pending. No unrelated full cross-platform qualification claim.
- [Structured evidence](../../evidence/M0/H3414-LINUX-BOUNDED-LOG-FILE-20270102.json). No change to global journald configuration, network protocol, Windows or Android settings, or default standard output.
