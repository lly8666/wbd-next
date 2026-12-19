# H3080 Android Root application route selection

H3079 experimentally separated UDP family selection from late OUTPUT filtering. For single, selected and all ordinary app scopes, request a per-UID IPv6 unreachable route after the mandatory guard. Preflight the priority range before journaling. Preserve local DNS interception via TCP/UDP 53 and retain OUTPUT protection. Root carrier sockets and excluded UIDs keep their existing paths. Remove exact rules in reverse order during Stop or recovery. No VPN service activation or link toggle. The resolver cache, app-private lookups and framework LinkProperties are not changed.

[Build 50495654753](https://github.com/lly8666/wbd-next/actions/runs/50495654753) verified including ARM64 APK and native payloads. [Android 16 replay](https://github.com/lly8666/wbd-next/actions/runs/50496047751) passed 3/3. Protected apps saw immediate IPv6 unreachability, IPv4 worked and excluded apps retained IPv6. Stop restored reachability. Managed DNS and HTTPS passed separately. See [receipts](../../evidence/M0/H3080-ANDROID-APP-FAMILY.json). No claim of physical app recovery.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Earlier per-app IPv6 route rejection in Root mode with exact cleanup, fallback and diagnostics."}
```

50495485306 failed an important DNS6 control. The UID decision and port-specific lookup passed, but OUTPUT mark rerouting never reached the local redirect. Replace the port exception with exact advertised resolver /128 lookups. Only a managed, scoped port 53 redirect may reach the relay. Retest other ports and addresses against OUTPUT as well as the no-resolver path.

54b352fcbfaeea2bf1b28a89b3a85508b9801b7f passed 50495654755, including managed UDP and TCP on an IPv6 resolver, wrong mark, excluded UID, ordinary and absent resolver addresses, double cleanup. Replay its binaries only. Android API 36 cases separately require all ordinary apps with IPv6 server and single selected UID with IPv4 server, an early no-send UDP ENETUNREACH control, excluded traffic, protected IPv4 and Stop. Managed DNS and HTTPS use a third isolated guest.
