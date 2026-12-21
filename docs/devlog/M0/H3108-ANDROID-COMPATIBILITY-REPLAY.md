# H3108 Android 兼容性原包复测

```feature-impact
{"kind":"none","ids":[],"reason":"Test-only replay of the existing signed 0.3108 product after discovering emulator Ethernet and incomplete offload fixture state."}
```

产品固定为 `d1e7a77c125f7a9ce3529507fee4f4d1f9ed774a`，原 [构建 50784672759](https://github.com/lly8666/wbd-next/actions/runs/50784672759)；没有重新签包。
首轮一些旧 AVD 的 Ethernet TAP 无真实框架网络或 DHCP，因此核心业务未进入原生隧道。兼容矩阵改用已验证的官方经典 Wi-Fi 模型和真实 DHCP、普通 UID、真实 TCP/UDP。
Android 12L 共享用例保留实际系统报告的空闲字段，不把夹具下游状态当作厂商硬件证明。UI 的旧版转储读取只在偶发缺失时重试，不允许沿用旧画面。

旧 AVD 专项：将两条夹具专用 TAP 接到同一个无物理上联的隔离网络，仍要求 Android 自己取得已核验的 DHCP 地址；Android 13 补普通测试 App 前台对照。两项均不改产品。
