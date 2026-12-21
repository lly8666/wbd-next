# H3101 Android Root Wi-Fi／USB 兼容层

```feature-impact
{"kind":"updated","ids":["android-root-tether"],"reason":"Adapt the VPN Hotspot Android forwarding-owner, scoped firewall/translation chains and platform route ordering to the original WBD TUN, and stage already-active shared interfaces before the unchanged native connection."}
```

原 0.3099 手机证据：自动和手选都只读回规则，零真实去程、回程和新 NAT；
手机主人确认也不是固定某种 FEC。旧成功分支在原生建链前准备活动共享接口，
而 0.3099 的手动入口只恢复规则顺序。H3101 把生命周期和实际路由布局一起重做，
而不是再让用户每次切单个设置验证。

参考 Apache-2.0 的 [Mygod/VPNHotspot](https://github.com/Mygod/VPNHotspot/tree/8e5f6f72a1b9c9f47c08b419097342dcc4dfdc36)
的 [路由生命周期](https://github.com/Mygod/VPNHotspot/blob/8e5f6f72a1b9c9f47c08b419097342dcc4dfdc36/docs/vpnhotspotd/routing.md)，
按 WBD 现有 Android Root/Go 实现适配，不把其 Kotlin/Rust 业务、VPN、
IPv6 NAT、管理 DNS、系统 IPsec 策略或客户端授权模块引入 WBD。

- 当启动前 Android 已确认活动 Wi-Fi/USB 接口时，在 Android 专用原生入口先
  建立净得 Android `netd` 的具名共享转发请求，准备可确认已停的硬件加速与
  已识别的软件加速。原 Go 的建链、TLS、认证及 FEC 调用未改。
  未知硬件状态不冒充软件路径；`ndc` 不可用时不写全局 sysctl，只承认现有
  已启用的 IPv4 软件转发。
- Android 核实的 L3 接口及其实际桥成员作为一个生命周期；只暂停该组内
  已识别、可恢复的 AOSP tether 上行 hook，不动载体或普通 App 的接口。
  新加入的客户机不用重复改规则，接口确实变更才按原范围撤销重建。
- 用 WBD 自己的 per-slot IPv4 FORWARD／SNAT 链，准确限定共享口↔WBD TUN、
  所选网段及已认证的租约。每个 IPv4 表以单次
  `iptables-restore --noflush` 成组提交，网卡绑定保持精确。默认在 Android 16
  本地网络与原共享出口两个策略优先级之间；手选保留前面的老 IPv4 选路。
  保留原 DNS 路径、IPv6 边界、载体与直连分流。未借用其不可判归属的
  全局 netd NAT 注册。异常和 Stop 精确移除本次链和具名请求，不清系统表。
- 默认不测包。设置中的“记录一次共享路径”可随同一次实际联网试用；
  停止后导出即可，避免另装诊断包或重复测试开关。
