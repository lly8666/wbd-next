# H3108 Android 兼容性原包复测

```feature-impact
{"kind":"none","ids":[],"reason":"Test-only replay of the existing signed 0.3108 product after discovering emulator Ethernet and incomplete offload fixture state."}
```

产品固定为 `d1e7a77c125f7a9ce3529507fee4f4d1f9ed774a`，原 [构建 50784672759](https://github.com/lly8666/wbd-next/actions/runs/50784672759)；没有重新签包。
首轮一些旧 AVD 的 Ethernet TAP 无真实框架网络或 DHCP，因此核心业务未进入原生隧道。兼容矩阵改用已验证的官方经典 Wi-Fi 模型和真实 DHCP、普通 UID、真实 TCP/UDP。
Android 12L 共享用例保留实际系统报告的空闲字段，不把夹具下游状态当作厂商硬件证明。UI 的旧版转储读取只在偶发缺失时重试，不允许沿用旧画面。

旧 AVD 专项：将两条夹具专用 TAP 接到同一个无物理上联的隔离网络，仍要求 Android 自己取得已核验的 DHCP 地址；Android 13 补普通测试 App 前台对照。两项均不改产品。

## 最终版本矩阵

这些是同一产品源码的官方 x86_64 AVD 回执。核心用例要求真实框架 Network、自有 DHCP 链路、
现有协议认证、实际 TUN、普通 UID 无指定 Network 的双向 TCP/UDP 和停止清理；未用实机 Root 授权代替。
ARM64 成品为[原签名文件](https://github.com/lly8666/wbd-next/actions/runs/50784672759/artifacts/17431236351)，
SHA-256 `260dd7e5b56e522345a10c9679bb89f23417e31f41d5ba6f6c21fcbad07fecbc`，minSdk 28，未重签。
测试脚本提交不改包内源码和二进制。

| Android | SDK | 安装／设置 | 真实 TCP/UDP | 实际系统共享状态源 |
| --- | --- | --- | --- | --- |
| 9 | 28 | 通过 | 未进入：自有 DHCP 未配置至 Wi-Fi | [ConnectivityService](https://github.com/lly8666/wbd-next/actions/runs/50787235685/artifacts/17432920167) |
| 10 | 29 | 通过 | 未进入：自有 DHCP 未配置至 Wi-Fi | [ConnectivityService](https://github.com/lly8666/wbd-next/actions/runs/50787235685/artifacts/17430973926) |
| 11 | 30 | 通过 | 通过 | [独立共享服务](https://github.com/lly8666/wbd-next/actions/runs/50786117118/artifacts/17430418780) |
| 12 | 31 | 通过 | 通过 | [独立共享服务](https://github.com/lly8666/wbd-next/actions/runs/50786117118/artifacts/17431837164) |
| 12L | 32 | 通过 | 通过 | [独立共享服务](https://github.com/lly8666/wbd-next/actions/runs/50786117118/artifacts/17431552926) |
| 13 | 33 | 通过 | [通过：测试 App 位于前台](https://github.com/lly8666/wbd-next/actions/runs/50787235685/artifacts/17430759582) | 独立共享服务 |
| 14 | 34 | 通过 | 通过 | [独立共享服务](https://github.com/lly8666/wbd-next/actions/runs/50786117118/artifacts/17431436666) |
| 15 | 35 | 通过 | 通过 | [独立共享服务](https://github.com/lly8666/wbd-next/actions/runs/50786117118/artifacts/17431169364) |
| 16 | 36 | 通过 | 通过 | [独立共享服务](https://github.com/lly8666/wbd-next/actions/runs/50786117118/artifacts/17430308760)，另验公共回调注册 |

- Android 12L 的[受控 Wi-Fi／USB NCM](https://github.com/lly8666/wbd-next/actions/runs/50786117118/artifacts/17429774913)
  及 Android 16 的[热点](https://github.com/lly8666/wbd-next/actions/runs/50784672759/artifacts/17431541405)、
  [Wi-Fi／USB](https://github.com/lly8666/wbd-next/actions/runs/50784672759/artifacts/17430903732)通过同源真实转发，
  证明了内核 Full Cone 激活、未联系过的自有对端回包、关闭后普通转发、隧道/分流 DNS、外层 IPv4/IPv6 和 Stop。
  下游外部 IPv6 没有模拟器正对照；Linux 有独立负例和退出恢复。共享类型由隔离夹具呈现，无实体热点/USB/OEM 加速证据。
- Android 9 的[热点专测](https://github.com/lly8666/wbd-next/actions/runs/50787235685/artifacts/17432071578)
  也止于自有 DHCP。两条夹具 TAP 的 DHCP 服务各次有租约记录，但旧镜像 Wi-Fi 接口未取得该自有地址；
  不等于 WBD 隧道故障，也不能证明真实业务兼容。
- Android 13 首轮后台基线未过，前台复测完成认证和业务。没有用它证明 Android 13 厂商后台策略、
  运营商切网、实体 ARM64、实体 Root 管理器或 Android 9/10 的仅 CLAT 路径。
