# H3285 clean Windows production ABI correction

The actual release-only package of 4cf2d1d3e55f898922994fb534f79262e29547f9 was **rejected** in two true Windows mode cold starts (Normal Fixed job 160597804673 and Game4 Fixed job 160597804858, [run 51943062250](https://github.com/lly8666/wbd-next/actions/runs/51943062250)). Go was unable to resolve wbd_m0_win_native_v3_start / wbd_m0_win_game_native_v5_start; actual startup failed before business and did not provide native Stop. No bad package is selected for delivery.

Independent actual PE export closure analysis: 94 non-test Go quoted wbd_m0_ production references (90 Win native including startup/control/Stop/rotation/rekey, plus four MTU budget) plus one GUI driver-status symbol, 95 total, only 91 available. The four missing symbols were Normal V3 start, Normal V1 TCP control, Game V5 start, and Game V4 TCP control. Linux ARM64 actual ELF strong UND closure 89/89 (test-only weak jumbo pause absent as intended); Android actual ELF 89/89.

Correction selected from 5f1386768c365231c3d256f26ff21a8ebe1577f2: remove incorrect feature gates around the actual production Windows attach structures, startup flag parsing, Normal V3/legacy Game V4/Game V5 launch and their real post-Apply TCP control interfaces. Preserve genuine validation, native owner mapping and existing Go use. No stubs, no return of test-only probe builds, no change to Linux/Android product source.

Require new package actual DLL export/LoadLibrary+GetProcAddress closure across all 95 Go and GUI references, negative test-only export gate, no-probe owner ABI tests, and actual representative Win Normal/Game business on the new package. All three delivery packages must record this corrected frozen source. No claim of repeating the user's physical original fault.

```feature-impact
{"kind":"updated","ids":["windows-native-transport"],"reason":"Retain actual production Win Normal/Game startup and TCP control ABI outside test-only probe feature; require positive release DLL closure as well as test-export absence."}
```
