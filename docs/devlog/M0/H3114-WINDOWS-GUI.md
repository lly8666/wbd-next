# H3114 Windows GUI

```feature-impact
{"kind":"none","ids":[],"reason":"Improve Windows presentation and preserve the user's dormant IP choice. Actual IP/DNS selection, CLI parameters, defaults and native transport are unchanged."}
```

The H3113 GUI saved the effective China-domain override on top of the
user's IP profile. H3114 keeps that override in the next-connection
configuration only, so turning off domain DNS returns to the saved choice.
It keeps the existing profile format, old field migrations, and the
native requirement for managed ordinary DNS. The new Network and DNS
pages distinguish IP destination policy, domain-based resolver choice,
and extra dedicated DNS host routes (not backup servers).

The two WinForms windows use Microsoft’s .NET Framework PerMonitorV2
configuration, adaptive and scrolling layouts, and a ten-frame
repository-native WBD icon. The packaged Go/Rust client, original
parameters, Microsoft driver bytes, and Wintun are retained from the
verified H3113 package; the same-source check refuses native drift.
The Actions fixture drives the packaged WinForms and original Go
configuration validation. Four DPI scales are exercised through the
Windows DPI message to real PerMonitorV2 windows. This is not a
physical multi-monitor or AX200 test.

## Verified Windows x64 delivery

- Product GUI: `60b655b6e06f67747bf99a471723d750f55a7d3a`. Native Go/Rust,
  parameter catalogue and existing official driver bytes remain the verified
  H3113 originals (`84111c2eaac58047eb2b5c2f2e9a86d089b8aefc`).
- [Final Windows trial](https://github.com/lly8666/wbd-next/actions/runs/50863021184/job/156989597900)
  passed 463 package self-tests, the real packaged Go argument validator for
  IP/domain/DNS settings, and the physical-window context query for `PerMonitorV2`.
- Four DPI sizes (96/120/144/192) and the return to 96 went through
  real Windows WinForms HWNDs with synthetic DPI messages in the hosted
  runner. Verified all four main actions, server rows and sidebar actions,
  IP/DNS scrolling, the switch setup window and picker controls. Inspected
  the 150% and 200% final renders. [Screenshots and receipts](https://github.com/lly8666/wbd-next/actions/runs/50863021184/artifacts/17465196079).
  No physical monitor switch, AX200, user's machine, or production endpoint test.
- Embedded all 10 original icon images (16–256 pixels) in both Windows
  executables. WBD executables remain unsigned. Wintun and WinXDP driver and
  catalogue Authenticode passed; `xdpapi.dll` remains byte-identical to
  the pinned Microsoft runtime despite its independent signature query
  returning `UnknownError`.

[Original CI archive](https://github.com/lly8666/wbd-next/actions/runs/50863021184/artifacts/17465196084):
`WBD-Windows-x64-H3114.zip`, 13,496,297 bytes,
SHA-256 `cb980d5b66361c018d10b2f6d5c8cc30609aed5da1da5593a3881002ea5f1b06`.
