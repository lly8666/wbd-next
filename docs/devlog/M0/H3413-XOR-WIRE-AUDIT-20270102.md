# H3413 isolated actual XOR outer packet audit (2027-01-02)

User requested actual packet-capture review of steady XOR transfer appearance. Reuse the H3412 exact production-source x86_64 and ARM64 bundles, with fixture-only delta verified. Each native job compares ChaCha and XOR in Normal/off, Fixed6, and Auto. Record cold TLS first-flight separately, then active real TCP and UDP, low-rate 80B/20ms echo, and 200ms RTT + 2% random loss per direction. Observe router's actual Ethernet/IPv4 TCP443 frames outside the endpoint TX path; report IP/TCP headers, MTU, flags, record length parsing, exact repeated sequence payload consistency, actual checksums and aggregate body byte statistics. Capture stays ephemeral; no raw PCAP or per-record bytes/digests published. The audit is structural, not a claim of full standard TLS in steady state or of traffic-classifier equivalence. No product implementation changes.

```feature-impact
{"kind":"none","ids":[],"reason":"Adds isolated capture measurement fixture/workflow only; no product implementation, behavior, protocol, configuration, or defaults changed."}
```

## Actual result

- [Action 53267231182](https://github.com/lly8666/wbd-next/actions/runs/53267231182), x86_64/ARM64 2/2 jobs, 12/12 sessions; exact production source `9aec5f7ddf6bfac02e4e54e5a82affeb94490b58`, test fixture `bdbfbc1d82cf2dba8f2697815a1eb14779670fb2`; [structured evidence](../../evidence/M0/H3413-XOR-WIRE-AUDIT-20270102.json).
- XOR 875,089 actual captured steady outer packets: 844,435 data packets, all single full TLS-like application record, and 30,654 pure ACK. ChaCha control 879,703 packets / 849,031 data. Both: zero observed record parse errors, IP/TCP checksum mismatches, fragmentation, >1460B IP packets or capture drops. Data flags PSH|ACK, complete data record declaration/actual length equal. XOR weak phase 9,562 same-SEQ repeated payload observations byte identical, zero conflicts.
- 12 cold captures each genuine first client TLS ClientHello / server ServerHello, 679B/127B first records; SYN/SYN-ACK MSS 1420, server early application bytes zero. Not a full TLS transcript/decryption audit.
- Aggregate body-byte entropy (bits/byte, observed side/scene range): XOR active 7.999092–7.999351, weak 7.999178–7.999360, low-rate 7.956454–7.965706; ChaCha control active 7.999989–7.999997, weak 7.999990–7.999997, low-rate 7.998024–7.999748. Repeated low-rate fixture traffic has observable statistical difference, no all-zero record bodies or literal repeated fixture voice run observed. This is not proof of encryption strength or equivalence to any traffic classifier or standard TLS.

## Read-only cross-platform log retention audit

- Windows portable GUI: `logs/client.log` >2 MiB rolls to `logs/client.previous.log`, replacing previous; normal total approximately 4 MiB plus individual line overshoot, UI queue 256 and text trims >400 to 300 lines. Same process for WinXDP/WinDivert. Bare CLI externally redirected regular files are not covered by GUI rollover. Checked original exact legacy GUI blobs plus assembly manifest and current ApplyView.
- Android RootService merges native stdout/stderr into a read pipe, does not persist raw native lines. Selected typed `wbd-root-diagnostic.txt` receipts rotate with `.previous` before exceeding 16 KiB each (32 KiB combined). System Logcat controlled by OS. Optional user-started App trace lasts ≤120s, bounded streams, newest two ZIP archives retained normally; manually exported copies are not automatic logs.
- Linux standalone client/server emits stdout/stderr, no WBD-owned rolling file. Shell redirection can continue growing during a long-running process. Managed `wbd-next.service` relies on systemd journal retention and has no explicit application-specific cap; `wbd-next logs` prints last 80 lines, not a retention setting. System journal settings depend on host. No current physical deployment or 24h log-retention behavior measured.

No product or logging implementation change selected.
