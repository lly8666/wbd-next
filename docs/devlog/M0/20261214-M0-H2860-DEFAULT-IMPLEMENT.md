# H2860 — implement selected W1Q candidate

H2859 decision implemented. Select once in native attach and pass same value to TX loop. WinXDP Normal/Fixed default W1Q; explicit historical dual, W1, W1Q retained. Auto/Game/non-WinXDP unchanged. Unit test default choice; actual unset environment verification on exact new source, Normal down GE0 and Fixed both directions GE20. Linux same frozen H2853 GE20 RAW/train8 vs L4 COPY on two ISAs; no Recovery. No new production option, no main change. See H2859 decision for L4 generic default OFF due single-peer static egress. All new-source results pending.

```feature-impact
{"kind":"updated","ids":["windows-native-transport","linux-raw-tun"],"reason":"Select experimental WinXDP Normal/Fixed W1Q default and document explicit L4 selection versus generic RAW default with scoped evidence."}
```
