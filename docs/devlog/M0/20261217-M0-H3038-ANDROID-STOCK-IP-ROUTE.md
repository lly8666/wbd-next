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

## First device gate

Exact source `885c078a71269f4c0ec4044da215096f4fc3c02a`,
[run 50034181676](https://github.com/lly8666/wbd-next/actions/runs/50034181676)
and [device receipt](https://github.com/lly8666/wbd-next/actions/runs/50034181676/artifacts/17106517694):
x86_64/ARM64 Android and Linux builds pass. Stock x86_64 Wi-Fi now completes
original TLS/lease and both Rust owners; Android installs/removes its owned
UID route, both shared TUN readers join and Android's exact kernel rule
clears on Stop. This does not pass traffic: the ordinary fixture App's
first UDP send explicitly bound to the lease returned EPERM with no TUN
packet on either side. The program was authenticated, not delivering.
Compare ordinary unbound sockets and a private WLAN positive control before
assigning fault to source address, fixture permission or production UID
routing. Do not modify Android security policy to create a pass.

The same native bytes on [run 50035951512](https://github.com/lly8666/wbd-next/actions/runs/50035951512)
isolated the failure outside the product, before starting either native
process. The newly written ordinary UID test App with no foreground Activity
gets the same first sendto EPERM on a direct pre-product trusted private
WLAN datagram, even with no bind, correct wlan0 source/route and a waiting
host listener. The prior H3038 App-path refusal cannot attribute a product
route defect. The historical ordinary traffic fixture actually displayed an
Activity while exercising the normal sockets, which differs from this
test. Reuse that Activity lifecycle as a controlled ordinary app case;
no netd, firewall or SELinux policy edits.

[Run 50036645434](https://github.com/lly8666/wbd-next/actions/runs/50036645434)
reused the same native source. Stock Android Normal IPv4 is now
scope-qualified: authenticated lease /32; the ordinary unbound UID
selected that lease, sent/received exact TCP 65,573/131,101 bytes with
EOF and four UDP echoes (2,907 bytes per direction). Private Wi-Fi
TCP/UDP before and after Stop uses the WLAN address. Both native readers
join, both owned TUNs disappear, Linux L4 146/146 pending0 and the Android
route is removed; adbd returns to UID 2000, Enforcing stays on.
The no-foreground direct control also passed in this run, so focus is
not proved the sole cause of the earlier EPERM. This is not physical
ARM64, APK root-manager launch, or other modes/historic feature evidence.
