# H3216 Windows IPv4 authenticated peer MSS Wintun MTU
Normal Off/Fixed/Auto and Game2/4 Off/Fixed previously used local pre-TLS nominal Wintun MTU on IPv4; only IPv6 narrowed after the authenticated association / group. Generalize existing family-correct Rust MTU oracle to both families before OpenTUN/owned OS plan/WAL/Apply. Take actual peer raw SYN MSS across every original authenticated lane, min TLS client/server record cap, original local physical effective outer and current planned inner; header20 is real native DATA while SYN-only options are not deducted. Record/FEC/Game reservations unchanged. Invalid/missing peer MSS or <576 result rejects before owned TUN, no fabricated fragmentation or weaker validation. Existing IPv6 calculation preserved; existing MBB/rekey guards retain Wintun and refuse incompatible lower-cap same-generation candidates. Actual cold reauth recomputes. Native Windows unit scope and Rust exact mode/cap tests, same-source complete Win package with bundled vendor drivers (WBD binaries are not code-signed), asymmetric original real Windows1460/Linux1400 across seven modes with exact received peer MSS (Normal server encoded SYNACK witness; Game actual authenticated per-lane minimum plus server preparation), post-TLS result, original Win32 receipt, independent Get-NetIPInterface NlMtu, near-boundary UDP and TCP hash/EOF, both Stops. Same source Android0.3216 and ARM server package plus normal functional qualifications. No deployment; physical device not assumed.
```feature-impact
{"kind":"updated","ids":["dual-rust-tcp"],"reason":"Use the existing authenticated minimum peer raw MSS and bidirectional record cap for Wintun on both outer address families and all native Windows modes; no packet format or FEC changes."}
```

## Frozen product qualification, 2026-12-25 UTC
Product source `2cb0534bb08e278fbe0b8ba8c1168a009f37d845`, tree `68629080a345b24a54dcefc7621be4cd82523924`; all deliverables are from release run [51804205975](https://github.com/lly8666/wbd-next/actions/runs/51804205975). Subsequent qualification commits change test harness/workflows only, not these package bytes. No main promotion or deployment.

### Windows
- Original Go authenticated MSS unit test all ten inputs PASS, existing IPv6/rotation/QoS selected tests PASS; Rust MTU oracle all 5 module tests PASS, including asymmetric IPv4 minimum and record/SYN constraints and IPv6.
- Packaged GUI self-test 468 checks PASS, uplink chooser PASS; Windows native XDP/Wintun + WSL2 actual Linux peer (no Npcap), 7/7 symmetric modes PASS. 
- Actual narrower IPv4 peer, Windows outer 1460 unchanged. Original release Normal/Fixed/Auto plus exact package Game fixture retry [51804631094](https://github.com/lly8666/wbd-next/actions/runs/51804631094), all seven modes PASS at server outer 1400:

| Mode | Lanes | Server outer | Peer MSS/record cap | Pre-TLS planned | Post-TLS = Win32 NlMtu = Linux TUN | UDP bytes per direction | Original artifact ID |
|---|---:|---:|---:|---:|---:|---:|---:|
| Normal Off | 1 | 1400 | 1360 | 1389 | 1329 | 2847 | 17856486091 |
| Normal Fixed | 1 | 1400 | 1360 | 1375 | 1315 | 2833 | 17856482093 |
| Normal Auto | 1 | 1400 | 1360 | 1375 | 1315 | 2833 | 17856193386 |
| Game2 Off | 2 | 1400 | 1360 | 1373 | 1313 | 2831 | 17855869448 |
| Game4 Off | 4 | 1400 | 1360 | 1373 | 1313 | 2831 | 17855562913 |
| Game2 Fixed | 2 | 1400 | 1360 | 1358 | 1298 | 2816 | 17856031716 |
| Game4 Fixed | 4 | 1400 | 1360 | 1358 | 1298 | 2816 | 17855993993 |
| Normal Off | 1 | 1280 | 1240 | 1389 | 1209 | 2727 | 17856351357 |
| Normal Fixed | 1 | 1280 | 1240 | 1375 | 1195 | 2713 | 17856406098 |

Each of these nine actual test cases has 4 ordinary UDP datagrams per direction (47, 512, 987, and inner-28 payload bytes) and cross-checked exact independent SHA256; TCP 65,573 bytes up and 131,101 down with independent exact hashes and EOF, both owned Stops PASS. This validates near-MTU business behavior, not a separate on-wire DF fragmentation audit. Normal 1400/1280 original encoded SYNACK options respectively 02040550 and 020404d8. Game's server path does not emit Normal's wire-option marker; actual authenticated Windows minimum across every lane plus exact Linux prepared MSS/cap, lane count and both OS readbacks establishes the real result. Initial four asymmetric Game failures were only the erroneous absence-of-Normal-marker assertion, superseded by passing the same frozen binaries with corrected fixture. Extra Game4 Fixed outer1280 case remains infrastructure-only WSL import incomplete as of this checkpoint; not counted as product pass or fail.
 
### Other platform qualifications
- Native ARM64 install/Ready/config-restart/Stop/reinstall/uninstall PASS; private-lan 18/18 HTTP/UDP/ICMP with scoped forwarding/default-drop preserved and owned cleanup. GLIBC2.31 build baseline; ELF needs max2.17 Go, max2.29 engine.
- Android native AMD64/ARM64 builds, exact signed APK, API36 Normal Off and Auto, Game2, actual APK FEC mode switches PASS. Original Game4 both Off and Fixed1 real TCP/UDP/FEC/Stop passed but final adb unroot returned closed. Frozen original-fixture retry [51805699355](https://github.com/lly8666/wbd-next/actions/runs/51805699355) Game4 2/2 complete PASS. Normal Fixed original and 1 of 2 frozen replays had exact business/FEC data and owned cleanup but final client requested1/applied0/pending=true while server applied1; other replay complete PASS. Thus every 6 Android qualification groups has at least one complete pass, **not** a clean repeated Fixed-state convergence claim (short tests 1/3 strict success). Android packet-plane runtime is unchanged in H3216; this is a separate observed FEC feedback timing issue, not established H3216 regression. Separate 35s still-live FEC settle fixture retains exact terminal assertion; initial attempt had missing local time import corrected in `16d659cd0`; extra check pending at this checkpoint. No physical phone/NIC/Internet-field testing.
 
### Actual verified archives
| Filename | bytes | SHA256 | run artifact |
|---|---:|---|---:|
| WBD-Windows-x64-H3216.zip | 13555657 | 760adfbe7cecb37b1f97e514627153581ca334da0ae19181e2796309ae63a3f0 | 17855029119 |
| WBD-Root-0.3216-arm64.apk | 9549547 | 0fa8c61dcefd8b549823d081ca039bd789c1d35baf9aa3c00a4c5d6ba9c835ef | 17856090681 |
| WBD-Linux-ARM64-H3216-server.tar.gz | 8203856 | ef5cb16c086be1da786fe246f0eda177080fb6bbb7dcd728cff9c103dc5bb176 | 17856465980 |

Wrapper SHA/CRC, inner SHA/CRC or tar member hashes, source manifest and architectures independently checked. Windows GUI labels H3216; 19 manifest-listed package files exact; WBD-owned binaries not code-signed, Wintun/xdp.sys/xdp.cat Authenticode Valid, xdpapi.dll UnknownError (not asserted Valid). Android APK v3 verification true with qualification signer only, not guaranteed to update a previously installed APK with a different cert. ARM package includes executable service installation/management entrypoint, server, native library and checksums, not product-signed. No production release or deletion of old packages.
