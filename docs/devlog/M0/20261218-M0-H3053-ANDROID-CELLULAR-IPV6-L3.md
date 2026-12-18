# M0 H3053 — Android native IPv6 on verified L3 links

- Exact H3052 handset receipt had successful HOSTNAME, CELLULAR, selected IPv6, actual Go arguments, marked IPv6 route, MTU and kernel TUN configuration, then exited before raw readiness or any observed SYN. No actual handset hardware type was exported.
- Source: the Go IPv6 cold receiver rejected a non-Ethernet NIC before opening any socket. Common native cellular interfaces have no Ethernet address, so this is a concrete product coverage gap at the exact observed boundary. Old handoff reports must not be attributed to this without a device framing receipt.
- H3052 controlled source `0c6afaf0592f46d73fdfde558fbb2c93405c6dc7`: compile/package 50222464670, same-link IPv4/IPv6 50222913678 both pass, two-link route 50222960620 has real link-local gateway/NDP, matching marked route, actual SYN/SYNACK on both links, native/UID ready, cleanup; overall FAIL later at inner IPv4 App UDP exchange. This is not a cellular fixture and was not reported green. H3052 exact [evidence](../../evidence/M0/20261218-H3052-ANDROID-SELECTED-IPV6-NATIVE-STARTUP.json).
- Keep native Bionic-selected Network/ifindex and exact IP/port receive matching, but use local L3 framing when Android kernel confirms an accepted no-MAC L3 interface. Existing raw IPv6 transmit, outer protocol, authentication, app DNS, privacy guard and Ethernet setup remain unchanged. Verify Rust steady Android TX/RX framing separately before changing Rust.
- Physical device and real Root Manager are separate from owned CI; no user server contacted.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Allow IPv6 cold frames on Android verified L3 cellular devices with unchanged transport and authentication, preserving Ethernet."}
```

## Acceptance

- Real stock Android API36 guest and Linux isolated host used ARPHRD_NONE native L3. On sealed source actual L3 byte-zero IPv6 UDP controls, SYN/SYNACK and protected TCP traffic, authenticated lease, true inner TCP 8193/4099 bytes and EOF, and UDP 61/1201 passed. Exact Linux L4, two exits 0, TUNs removed, stock adb returns to UID2000 and SELinux Enforcing. No modem, NetworkHandle or ordinary app routing claim in this standalone L3 arm.
- Wi-Fi IPv4/control and scope guard passed. IPv6 first case stopped in preconnect ordinary-app traffic, before product launch, and remains red in original record. Same-job IPv6 retry passed actual Ethernet framing and protected data/Stop.
- Official signed ARM64 artifact 17193957751, separately installable package; no handset Root Manager or cellular execution claimed.

## Prior feature card row retained (H3049)

```json
{
  "platform": "Stock Android API36 / exact Linux L4",
  "scope": "H3049 selected IPv6 TCP/UDP blocked; excluded/Stop preserved, outer 4/6 and real A/HTTPS pass.",
  "status": "FUNCTIONAL_PASS",
  "source_sha": "2dd5e59ccc614d806fae37beeef389be3173ab06",
  "evidence": "docs/evidence/M0/20261218-H3049-ANDROID-SCOPED-IPV6-EGRESS.json"
}
```
