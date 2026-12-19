# H3076 Android route scope selector

The signed Root APK uses one Connect action. The Apps page chooses all ordinary Apps (default), selected Apps, or the current Android user/profile system VPN preview. The Home summary distinguishes the active owner from the next connection. The profile codec retains the prior `all_apps` setting and package/UID records, including while the explicit system choice is active.

Android consent is only requested for system VPN. That mode reuses the existing Normal/verified-TLS IPv4 TUN path and does not apply Root-App split routing, managed DNS, UID exceptions, sharing or automatic reconnect. Their stored values are not reset. Existing Go/Rust protocol, authentication, FEC, IPv6 business rules and managed DNS code are unchanged.

Qualification: separate 0.3076 test package, Java codec/dispatch controls, one signed stock API36 APK selection/save/reopen and consent grant/deny exercise. Compare real ordinary IPv4 TCP and UDP through the signed APK's VpnService and exact source native program against an owned endpoint. The test launches the native owner using stock guest test adbd, not a mobile Root Manager. Pending exact run; no physical/carrier or video result.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Expose the existing Root App and Android system VPN transport as separate persisted route scopes with a common connection action."}
```
