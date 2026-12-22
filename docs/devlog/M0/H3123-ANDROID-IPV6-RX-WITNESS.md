# H3123: paired Android IPv6 cold-receive witnesses

**Observation only.** Privately supplied captures show the ordinary mobile
route reached the server, and the full server capture had correct TCP
checksums. The Android Go reader rejected matching candidates at TCP checksum
before TLS. The mobile driver and the path after server capture remain unverified.

* The selected-interface cooked AF_PACKET tap reads per-packet
  `PACKET_AUXDATA`. Its classic filter copies only the exact reverse
  IPv6 SYN-ACK's variable-length TCP header; no TCP data is recorded.
  The existing tap retains its SYN/RST/ICMP counters.
* The original Go reader records the actual parser result and a witness for
  its input header. Production socket flags, receive batching, checksum,
  handshake, admission, DNS and data path are unchanged.
* Keep up to two distinct, complete payload-free SYN-ACK observations per
  source per attempt; export only fixed-format numbers and hashes.
  No full header, IP, raw sequence, account, keys or application data.
* `tap_w` and `go_w` use `match.header.seen.expected.tcp_bytes.aux.result`,
  up to two comma-delimited samples; `-` means none retained.
  `match`: first 8 bytes of SHA-256 over the 32 IPv6 address bytes
  (source then destination) and the first 12 TCP bytes (ports and
  sequence/ACK), in network order. `header`: first 8 bytes of SHA-256 of the
  complete TCP header with its checksum word zeroed. These correlate
  observations, not packet origin. Hop limit and traffic class are not
  compared. `seen` and `expected` are four hex digits.
* `aux`: `v` kernel reports validated; `p` not ready; `n` no status bit;
  `u` metadata unavailable (including the unchanged Go socket); `t`
  truncated metadata; `x` contradictory flags. These never decide acceptance.
  `result`: passive `s`/`b` (software verification good/bad);
  Go `a`/`c`/`r` (accepted/checksum rejection/other rejection).
* One test after the private diagnostic package is ready: use the ordinary
  default mobile network and the same authorized server, dial once, stop after
  about 15 seconds, export from Settings → Diagnostics and recovery. If
  there is a fresh server capture, keep only the same short SYN/SYN-ACK
  window with full headers. For matching timed witnesses, if phone tap and
  Go differ, review the local copy and framing; if both agree and differ
  from server, the change preceded the Go reader. A checksum status bit is
  not proof of a driver fault.

[Linux packet socket metadata](https://man7.org/linux/man-pages/man7/packet.7.html)
and [Linux receive offload semantics](https://docs.kernel.org/networking/checksum-offloads.html)
explain the flags. No behavior or checksum exceptions are added.
