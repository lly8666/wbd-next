# H3083 Game cold retry and the local provisional TUN address

On stock Android 36 with exact 0.3082, fresh Game2/4 OFF passed owned
TCP/UDP/DNS. With one reused installation identity, Normal and Game2
passed but Game4 first hit server epoch reservations and then hit
NATIVE_LEASE_BIND/fail after a protected admission succeeded.
See [50515891161](https://github.com/lly8666/wbd-next/actions/runs/50515891161).

Game's path supervisor was pinning the previous TUN address on attempt
number 2 even when no authenticated IPv4 lease had ever been applied:
the only address was the local placeholder. After the first successful
lease and OS readback, keep the existing exact-address invariant for
all Game generations. Overlap always stays pinned; Normal is unchanged.
The original server's reservation, protected reply, Game group protocol,
authentication, FEC and IPv6 behavior are unchanged.

Fixed6 after existing server retirement reached Ready; scoped DNS and
47/1200/1232B UDP passed, but one first IPv4 TCP probe did not complete
and the subsequent Normal Off probe passed. Separate timeout, transfer
and EOF evidence is required; this patch is not a Fixed6 data fix.

```feature-impact
{"kind":"updated","ids":["android-root-client"],"reason":"Fix Game retries before the first authenticated lease was ever applied; retain exact verified TUN leases and all original admission and data-plane behavior."}
```
