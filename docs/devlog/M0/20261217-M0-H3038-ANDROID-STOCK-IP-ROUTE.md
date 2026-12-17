# H3038 · Stock Android effective route text readback

Continue the Android root edition; no change to ordinary `android/app`, the
wire protocol, TLS identity/admission, or any Android permission or firewall
policy. The same authentic Wi-Fi TAP work used in H3037 remains the relevant
device setup. Current old root-profile capability limits are unchanged.

Actual prior Android root CLI launch / Linux peer, both from
`757fa519c8b10e00fe195107c3fc4d189e71052c`, failed before TLS on stock route
readback. In addition to the exact hosted receipt, independently verified on
an owned AOSP Android 15 emulator: stock `ip -j route get` prints route text,
even though `ip -j link` prints JSON. Existing Android TUN readback helpers
are not changed.

Use the stock Android one-record text route observation with the actual
OS-installed Network mark. Keep exact peer, selected interface, source
assignment/address-family and interface/route MTU checks. Other Linux
platforms retain the JSON path. No substitute route or address from the
fixture. Freeze both Bionic builds and original Linux peer on the corrected
source, then run the same ordinary Android application TCP/UDP and owned
Stop oracle before extending modes. First source build/runtime not yet
accepted at this checkpoint.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Use the actual stock Android route-get output for the existing selected Network without relaxing ownership, route or MTU validation; Linux JSON and the outer protocol are unchanged."}
```
