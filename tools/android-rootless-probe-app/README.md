# H3418: normal installable Shizuku diagnostic

This APK has a distinct application ID, launch activity, non-debuggable release build, normal release version, signature, and no testOnly flag. The previous H3417 control APK was intentionally for instrumentation, not phone installation.

Open Shizuku first and start in user-authorized ADB/wireless-debugging mode. Open WBD 无 Root 检测, choose read-only or active check, approve the ordinary Shizuku permission request. The active check only uses the temporary local virtual link and standard local DHCP, does not test upstream or WBD traffic. A verified shell-owned package context is required. Results are copyable/shareable explicitly. No root is used or required; no hidden API policy or entitlement settings are changed.

The H3417 Probe.java implementation is shared by the GUI and CLI. H3418 initializes the existing Android ActivityThread in the genuine Shizuku user service process, if present. The APK is a diagnostic only; it does not modify WBD production clients.
