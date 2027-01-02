# H3426 Android native owned TAP fixture

Feature impact: none. Experimental diagnostics only; not WBD product transport or activation.

H3421 SOURCE b73d5ced0969b1fed0d073d830a4bc12495effae, exact H3425 module and crate declaration from da740dcd49bcfb35218eb084485415b1c3d40df3. Reuses the consented isolated H3421 shell control and single test TAP, without changing permissions or policy. Ordinary app transfers the received PFD to one Rust owner. JNI glue performs only transfer and report conversion. Rust validates actual ioctl/interface mode; no fallback on denial. Sends one complete standard local DHCP discover, observes matched offer with reported Ethernet/IP/UDP lengths, closes owned FD before Shell closes its setup lease. No external traffic or WBD protocol. Separate Android 16 x86_64 Google Play user test and Android ARM64 linked ABI are required; no runtime claim before exact Actions evidence.

```feature-impact
{"kind":"none","reason":"Only isolated diagnostic app and native fixture; no product activation, protocol, defaults, or runtime-path changes.","ids":[]}
```
