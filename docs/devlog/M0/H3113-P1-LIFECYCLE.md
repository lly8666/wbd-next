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

## Verified qualification and delivery

All packages contain product `84111c2eaac58047eb2b5c2f2e9a86d089b8aefc`.
Later commits were limited to the harness and this devlog. The Windows
test rerun uses the same ZIP, not a rebuild. Linux x64 qualification
uses the original same-source bundle and packages that exact server/engine.

| Area | Observed qualification |
| --- | --- |
| Windows startup | [Native Windows build](https://github.com/lly8666/wbd-next/actions/runs/50851553929/job/156949649064): normal TX thread creation failure injected at the thread-start result; returned an attach error and the next real thread could start. The shipped GUI passed all 463 checks. |
| Windows Stop & unexpected GUI child exit | [Normal Stop](https://github.com/lly8666/wbd-next/actions/runs/50853065821/job/156954887280) and [real WinForms process recovery](https://github.com/lly8666/wbd-next/actions/runs/50853849360/job/156957560966): selected the actual WSL vEthernet; each had TCP 65,573/131,101 bytes and four UDP datagrams each way. Verified default routes, removal of owned TUN address and lab route, and preservation of vEthernet. The hard exit has no joined Windows Stop claim. |
| Linux shared Game isolation | [Mixed peer retirement](https://github.com/lly8666/wbd-next/actions/runs/50854157461/job/156958605807): Game2 Fixed6 retired on existing health behavior; the Normal session continued on the same server PID during and after retirement, with 25 exact TCP/UDP rounds overall. The status-read error branch itself was exercised only by a narrow Go test. |
| Linux server queue & Full Cone | [Real x64 Full Cone business](https://github.com/lly8666/wbd-next/actions/runs/50853065821/job/156954887335): three configuration arms tested actual UDP endpoint behavior, ordinary TCP/UDP and owned cleanup. Go tests distinguished recoverable queue pressure from terminal errors and exercised propagation without killing a real queue. |
| Linux managed systemd | [Native x64](https://github.com/lly8666/wbd-next/actions/runs/50853065821/job/156954886737) and [native ARM64](https://github.com/lly8666/wbd-next/actions/runs/50851553929/job/156949649456): IPv4 Normal Off / IPv6 Normal Fixed6 with real IPv4 application TCP/UDP, joined Stops, install/config/restart/uninstall, and controlled hard exit of the disposable service. Verified a new Ready PID, original forwarding semantics, cleanup of old NAT/RST/Full Cone nft state, and unchanged unrelated chain. Recovery replay, ownership refusal and ordinary queue/session failures were also covered in nine selected Go tests with the race detector. |

In the shared-listener fixture, H3112 and H3113
[both](https://github.com/lly8666/wbd-next/actions/runs/50854157461) timed
out when the server-side application initiated a new TCP connection back
to the client, after a successful UDP request/reply. In both versions the
client-initiated TCP/UDP exchanges and their exact bilateral payloads
passed. This is a scoped preexisting result, not a failure introduced by
H3113, and was not changed. The first GUI hard-exit run exercised and
recovered the actual session but hit a verifier requiring joined-driver
Stop markers; the final run validates the distinct abnormal-exit evidence.

| Original archive | Bytes | SHA-256 |
| --- | ---: | --- |
| `WBD-Windows-x64-H3113-stability.zip` | 13,423,279 | `9b52c51e32dca0779ff20314d5f9b2f4dabdac7860c447aaf905a08924e99e66` |
| `WBD-Linux-x64-H3113-server.tar.gz` | 8,588,960 | `8437e18cb2b534958a711a1df7713c7a4199275eaf6dd91f63d48c7ce184b6a5` |
| `WBD-Linux-ARM64-H3113-server.tar.gz` | 7,925,971 | `58331ffc0a67df337f83fac5dbfbc42e62d5065eed59474cb6925f6233c23b8f` |

Windows WBD-produced binaries are unsigned. Wintun and the WinXDP
driver/catalog validated; the runtime DLL's independent Authenticode
check returned `UnknownError` but all five Microsoft runtime files
matched the pinned original 1.4.0 package. No new Android or Linux
client package is needed for these P1 changes. No physical AX200/Home,
Android handset, production server/driver/NFQUEUE failure, or legacy
iptables direct crash-recovery test was performed.
