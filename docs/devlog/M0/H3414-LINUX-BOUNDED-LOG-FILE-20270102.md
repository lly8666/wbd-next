# H3414 Linux optional bounded output log (2027-01-02)

User selected explicit Linux two-end log-file rotation. Add exactly one optional bare client/server flag `--log-file PATH`. Current and `PATH.previous` are each capped at 4 MiB; retain recent tail on selecting an existing oversize owned file. Existing Go stdout/stderr and native Rust stdout/stderr enter one blocking event-driven pipe and one sequential log writer. Rotate before ordinary log-line/chunk append; no compression, polling, extra process, per-packet FFI or data-plane change. One distinct owned file path per process; do not also redirect shell output to that same file. Default output is unchanged. Android and Windows remain unchanged. Log sink errors do not hold native data-plane or Stop; drain normal final receipts before restored descriptors.

Managed systemd remains on the existing journal default; administrators can configure system journal `SystemMaxUse=` and `RuntimeMaxUse=`; a modern named journal namespace can apply an independent policy, but the installer deliberately does not change global host journal policy. See [journald.conf](https://www.freedesktop.org/software/systemd/man/latest/journald.conf.html) and [systemd.exec](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html).

Qualification pending: actual same-source native Linux Go tests exercise strict caps, old tail and process descriptor capture/restore; actual x86_64/ARM64 native app flow uses both explicit log files with pre-existing oversized logs, original authenticated TLS/cipher, actual application hash/TCP/UDP, real Rust and Go output, retained previous tail and owned Stop. Reuse the existing H3411 native bundle build, which independently retains no-log-file ordinary functionality qualification. No CPU equivalence claim from the functional smoke.

```feature-impact
{"kind":"updated","ids":["linux-bounded-log-file"],"reason":"One optional Linux-native client/server CLI file sink with a 4 MiB + 4 MiB hard rolling cap; default stdout/stderr and systemd unchanged."}
```
