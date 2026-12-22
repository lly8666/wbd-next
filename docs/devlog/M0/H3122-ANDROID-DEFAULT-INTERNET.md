# H3122: Android ordinary default Internet network and local IPv6

## Field evidence

In the supplied Android Settings and browser screenshots the IPv6 address
matched. The two WBD selections showed different cellular interfaces and
different /64 prefixes. No capability snapshot identified their APN types.
The top Home card's address was the configured remote server. The former
picker displayed an arbitrary *representative local interface address* (IPv4
first on dual stack), not the system default network's IPv6 or the exit IP.

## Scope

* Use Android `ConnectivityManager.getActiveNetwork()` for Auto; do not
  silently use a different network when the default is missing/incompatible.
* Only general-use non-VPN networks may be selected. Cellular additionally
  requires `INTERNET`; exclude IMS and emergency IMS signalling networks.
  No `VALIDATED` requirement is added for starting on an eligible default.
  An explicitly selected ordinary Wi-Fi/Ethernet LAN can omit `INTERNET`.
* Display each usable local IPv6 assignment from that one Android Network's
  `LinkProperties`. Address display does not require the link to be a
  usable native WBD candidate; actual Start still checks the kernel interface.
  Label addresses marked temporary; do not present an expired or tentative
  address, guess a packet's source or contact a public IP lookup service.
  Keep actual IPv6 source selection with the existing native kernel route.
* Foreground default network/link changes refresh the address rows. The
  server field, local addresses, and site-visible exit aren't interchangeable.
* Unchanged: Go/Rust, DNS, IPv6 protection, wire handshake, authentication,
  validation and existing reconnect budget. No user-device/server deployment.

References: [Android network state](https://developer.android.com/develop/connectivity/network-ops/reading-network-state),
[capabilities](https://developer.android.com/reference/android/net/NetworkCapabilities),
[link addresses](https://developer.android.com/reference/android/net/LinkAddress),
[RFC 6724 address selection](https://www.rfc-editor.org/rfc/rfc6724.html).
The CI contracts cover general cellular vs restricted and signalling,
manual LANs and default/family matching; the hosted device job uses the
original signed APK on a stock API 36 emulator with an isolated owned
Wi-Fi endpoint and tests the real picker and dynamic address refresh, along
with the earlier native IPv6/DNS/Stop fixtures. It does not model a real
dual-SIM radio, a carrier's APN capabilities, or real device Root grants.
