# H3417 Android non-root virtual-network capability diagnostic

This standalone, ABI-independent DEX/JAR checks actual Android shell identity, app-visible system API availability and permissions, and (only on an isolated test device) a temporary virtual test TAP and system-managed virtual tethering. It does not modify WBD, change system permissions, bypass hidden-API policy, change carrier entitlement, or test WBD packet transport.

Read-only test requires user-authorized ADB, no root. Do not use `adb root`. On a test device:
```
adb shell id
adb push wbd-rootless-probe.jar /data/local/tmp/wbd-rootless-probe.jar
adb shell chmod 444 /data/local/tmp/wbd-rootless-probe.jar
adb shell "CLASSPATH=/data/local/tmp/wbd-rootless-probe.jar app_process /system/bin org.wbdnext.rootlessprobe.Probe"
adb shell rm /data/local/tmp/wbd-rootless-probe.jar
```

Actions also invokes `--active` on a fresh isolated emulator. It tests whether the existing granted permissions allow creating a TAP and requesting system-managed virtual tethering without overriding entitlement. It sends a bounded standard DHCP discovery only on the temporary TAP, then closes it; existing tethering is not touched. The report distinguishes API access, permission, interface creation, tethering callback, matching DHCP offer and removal. Local DHCP success is **not** evidence of upstream forwarding, WBD, or no-HOL. Unsupported or denied capability is a valid diagnostic result; it is not a passing rootless WBD result. ADB shell is a useful comparison with Shizuku shell, not proof of a Shizuku GUI integration.

For privacy, the report contains OS build fingerprint, model and capability fields; it does not collect user app traffic, account data, or network credentials.

The second artifact is a test-only Android instrumentation APK. Actions uses the official UiAutomation shell-permission delegation in the isolated emulator separately from the actual shell UID probe, to distinguish a context/attribution mismatch from the permission decision. It is not a consumer GUI or a proof of Shizuku integration.

The shell test validates package ownership and application attribution before a privileged tether request. If its native framework context factory is unavailable or ownership is inconsistent, it reports an attribution/availability problem and does not attempt the request. No permission denial is overridden.
