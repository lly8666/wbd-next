# H3444 product integration API (experimental)

No product activation, no alternative TLS/auth path, no Root entry change.

The existing ordinary VpnService host receives normal system consent, enters
foreground service, and creates one `org.wbdnext.android.AndroidInnerTunOwner`
with explicit authorized route configuration (e.g. selected app scope, routes,
DNS, underlying network). It must not create a TUN before the existing Go
authenticated callback. The Java owner calls Builder only after native invokes
`establishForNative(String leasePrefix, int mtu)`; Java retains the PFD and
returns one detached dup. On revoke, host calls disableAcquisition(), signals
native cancellation and waits for the original Stop before releasing the
owner. No independent main or JNI application entry is supplied here.

Host JNI wrapper passes borrowed JNIEnv and Java owner jobject into its existing
Go entry on the same JNI thread. v4productcli.NewAndroidInnerTunJNI(env,owner
uintptr) retains a per-session global ref and attaches/detaches calling Go
threads as needed. The native Go rootless owner calls
NewAndroidInnerTunProvider(c, outerLinkMTU, jni). The outerLinkMTU must be H3441's genuinely observed effective virtual outer-link
bound (TAP/consumer ceiling and any verified upstream-link bound). Do not infer a
guest physical route PMTU; leave c.underlayBudgetMTU zero without observation.
Assign provider.AcquireAuthenticatedTun to the existing typed config and
provider.Close as CleanupOwnedNetwork. This constructor reuses
checkExpectedClientLeaseBeforeOS, originalNativeDeviceMTU, min(client,server)
and deriveOuterMTUBudget (Normal only), systemTunName and the exact owned Android address/MTU validation. Ordinary app Go net.InterfaceByName was measured to return netlinkrib permission denied on Android16; rootless therefore uses authorized owner public Java NetworkInterface actual readback and compares it to the exact FD-derived name, authenticated /32 and real budget. It does not return Builder request values, weaken checks, or alter the old Root readback. No experimental constant enters product
budget. The Go returned os.File remains owned by the provider; original
NewV4LinuxSharedTun/attachKernelTun clone their references, and existing
V4StopThenCleanupNetwork drains them before provider.Close releases Go then Java.
The callback's ctx cancellation is checked before/after establish and readback;
after successful callback the host's actual session Stop owns lifecycle.
Closing an unavailable/revoked authorization does not reacquire it.

The runtime test reuses H3436's isolated local test and new provider/JNI/Java
source, but uses a fixture-only budget (not the original product admission).
The separate c-shared product assembly compile links the real provider
constructor and method symbols without calling the product. Host/unit tests
use file descriptors purely as ownership fixtures; never fake native auth.

```feature-impact
{
  "kind": "none",
  "ids": [],
  "reason": "Isolated internal ordinary-app inner TUN provider and test wiring only. No existing product or Root feature is enabled or behavior changed; no rootless product entry/authenticated carrier is wired. Product integration requires a separate feature declaration with genuine end-to-end evidence."
}
```
