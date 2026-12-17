# H2998 — IPv6 Linux native carrier foundation (NOT_RUN)

User scope: IPv6 outer only; leave inner IPv4 business and existing IPv6 skip unchanged. H2995 NODELAY/PN4096 remain defaults. H2996/H2997 governance PASS only.

Reuse existing Linux AF_XDP ring, ready-only header scatter, AF_PACKET recvmmsg and existing scoped Stop/borrow fences. New IPv6 exact kernel filter compares both 128-bit addresses and ports, with fixed IPv6 next-header TCP. Actual route/neighbor lookup uses ip -6 and EtherType 86dd, same netlink watcher with IPv6 route revisions; existing IPv4 path retains its own revision. IPv6 PMTU reads IPV6_MTU on the existing style of interface-bound, non-transmitting UDP route query, not a UDP DATA transport. No new thread, timer, packet-time FFI or fallback carrier. Added filter structure test. Not compiled or qualified yet; product owner ABI, Go cold raw I/O, WinXDP, endpoint selection and end-to-end remain incomplete. No full product test dispatched on incomplete source.

H2999 correction: original H2998 governance run 49945428297 failed solely because this devlog lacked the required declaration. Preserve that failure. Cursor run 49945516954 passed; runtime/compile remain NOT_RUN.

```feature-impact
{"kind":"none","ids":[],"reason":"IPv6 carrier methods are not connected to public product yet; no new default or user-visible setting."}
```
