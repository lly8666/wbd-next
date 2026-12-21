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
configuration, adaptive and scrolling layouts, and a nine-frame
repository-native WBD icon. The packaged Go/Rust client, original
parameters, Microsoft driver bytes, and Wintun are retained from the
verified H3113 package; the same-source check refuses native drift.
The Actions fixture drives the packaged WinForms and original Go
configuration validation. Four DPI scales are exercised through the
Windows DPI message to real PerMonitorV2 windows. This is not a
physical multi-monitor or AX200 test.
