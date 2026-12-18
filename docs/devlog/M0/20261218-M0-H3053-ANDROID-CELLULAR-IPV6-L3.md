# M0 H3053 — Android native IPv6 on verified L3 links

- Exact H3052 handset receipt had successful HOSTNAME, CELLULAR, selected IPv6, actual Go arguments, marked IPv6 route, MTU and kernel TUN configuration, then exited before raw readiness or any observed SYN. No actual handset hardware type was exported.
- Source: the Go IPv6 cold receiver rejected a non-Ethernet NIC before opening any socket. Common native cellular interfaces have no Ethernet address, so this is a concrete product coverage gap at the exact observed boundary. Old handoff reports must not be attributed to this without a device framing receipt.
- H3052 controlled source `0c6afaf0592f46d73fdfde558fbb2c93405c6dc7`: compile/package 50222464670, same-link IPv4/IPv6 50222913678 both pass, two-link route 50222960620 has real link-local gateway/NDP, matching marked route, actual SYN/SYNACK on both links, native/UID ready, cleanup; overall FAIL later at inner IPv4 App UDP exchange. This is not a cellular fixture and was not reported green.
- Keep native Bionic-selected Network/ifindex and exact IP/port receive matching, but use local L3 framing when Android kernel confirms an accepted no-MAC L3 interface. Existing raw IPv6 transmit, outer protocol, authentication, app DNS, privacy guard and Ethernet setup remain unchanged. Verify Rust steady Android TX/RX framing separately before changing Rust.
- Physical device and real Root Manager are separate from owned CI; no user server contacted.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Allow IPv6 cold frames on Android verified L3 cellular devices with unchanged transport and authentication, preserving Ethernet."}
```
