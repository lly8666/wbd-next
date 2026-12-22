# H3124 Android IPv6 receive field diagnostics

0.3124 is a read-only qualification APK. It has a separate Android package
since the existing qualification workflow generates a fresh signer per build.
Stop the older APK before running this build. This does not change packet
admission, outer transport, authentication, data-plane, DNS or route policy.

The existing tuple/sequence and header fingerprints, observed/expected
checksum and verdict are unchanged. For up to two distinct payload-free
SYN-ACKs per view per attempt, the export adds:

- tap_f and go_f: MATCH.HEADER.UTC_MS.IPV6_VTCFLOW_HOP.TCP_CONTROL_WINDOW_URG.OPTIONS.
  The pair MATCH and HEADER joins the field row to tap_w/go_w. UTC_MS
  is the passive kernel timestamp or the Go observation time; zero means
  unavailable. IPv6 stores only its first four bytes (version, traffic class,
  flow label) and hop limit. TCP stores the data offset, reserved bits and
  flags, window, and urgent pointer in wire order. Ports and sequence numbers
  participate only in the existing digest, not as additional raw fields.
- Ordered option codes: m plus four hex digits (MSS), w plus two (window
  scale), s (SACK permitted), t plus sixteen (timestamp and echo), and n plus
  two (NOP run length). k identifies an option with no value bytes. h records
  type and length plus the first eight SHA-256 bytes of the complete opaque
  option. p and x record length and a digest for the EOL/padding span or
  incomplete option tail. An empty list is a dash. Underscores separate codes.
- tap_aux counts all matching reverse SYN-ACK candidates by reported state in
  n/v/p/x/t/u order (no flag, validated, partial, contradictory, ancillary
  truncated, unavailable). It includes repeated observations and is not a
  server-identity or wire-delivery claim.

The passive filter and product socket/validator are unchanged. No application
content, IP address, raw sequence values, or opaque option contents enter the
new fields. The diagnostic is private. It shows the local observation; a
peer-side capture for the same flow is needed for a field-by-field comparison.

CI checks the unchanged product paths, known typed options and redaction,
genuine private ordinary TCP, the same-source Android 16 signed APK against
a private peer capture, and the actual diagnostic Settings export. No
physical modem or user's device is touched.

