# H3113 cross-platform lifecycle audit follow-up

```feature-impact
{"kind":"none","ids":[],"reason":"Restore existing network owner cleanup, startup failure reporting and session isolation without introducing a user mode, setting, entitlement, handshake or wire format."}
```

Frozen product: `84111c2eaac58047eb2b5c2f2e9a86d089b8aefc`.
The five P1 audit items apply to Windows native Normal startup and emergency
GUI recovery, and to Linux shared Game retirement, Full Cone service error
propagation and managed-service network recovery. There is no Android or Linux
standalone client feature change.

- A thread-start error unwinds WinXDP startup rather than crossing the native
  API as a panic. Sudden GUI child exit reuses existing original WAL
  recovery after clearing stale UI connection state. An ordinary Stop
  still uses its original joined path.
- A Game status failure is local to the affected game group unless
  retiring the group itself or the common transport fails. Server
  Full Cone ignores recoverable queue pressure; terminal queue loss hands
  shutdown back to the existing service lifecycle.
- The installed canonical Linux service records exact owner state before
  mutating network configuration. systemd can replay it after unexpected
  exit or on next service start. A clean Stop follows existing ownership
  cleanup; no generic rule sweep or adoption of unrecognised/legacy objects.
  This recovery is not a claim for arbitrary standalone socket paths.
- DNS/IPv6 rules, protocol, authentication, packet identities and defaults
  remain unchanged. The previous H3112 fix and evidence are distinct.

Initial [native run 50851553929](https://github.com/lly8666/wbd-next/actions/runs/50851553929)
passed native ARM64 business and systemd owner recovery. Linux x64 passed both
initial transport cases; its first extra shared-server TCP probe timed out
before Game started. Keep that result separate from the product fault branch.
The follow-up uses the same archived native binaries, routes application
traffic through an independent endpoint behind the server, and splits mixed,
Full Cone, service and Windows checks so one early failure cannot hide the
other results. No physical device or production deployment occurred.
