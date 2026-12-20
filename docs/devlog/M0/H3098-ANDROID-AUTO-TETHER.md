# H3098 Android Wi-Fi／USB 自动接管

```feature-impact
{"kind":"updated","ids":["android-root-tether"],"reason":"Preserve ordinary Android sharing until an active Wi-Fi or USB downstream becomes verifiable, then apply the existing WBD rules without restarting the tunnel."}
```

## 取舍和兼容

- 客机在接管前可使用 Android 原共享网络；界面明确区分“未接管”“已接管”。
  自动不是 VPN Service，也不改变手机的 DNS、原有建链、认证、FEC、
  服务器的物理 IPv6 出口或未接管的共享接口。已通过直连建立的连接不会
  随出口切换自动迁移；接管后以新连接的路径为准。
- Wi-Fi 和 USB/NCM 在**接口**级别建路，一次涵盖所有当前/将来加入的客机。
  Android 16 的已接管接口回调为首选；Root 可从紧凑系统报告的已共享状态、
  系统所用 Wi-Fi/USB 匹配表及实际接口索引/私有 IPv4 前缀重新确认。
  无法识别、类型冲突、未启动、仅本地热点、只出现邻居或网卡名都不构成接管理由。
- 回调注册失败不会销毁用户已打开的共享开关。受保护的系统广播和内核
  链路/IPv4 地址/IPv4 邻居事件只用于触发重新核对。系统广播的内容不作为
  凭据；不留客户 IP/MAC；无需逐包处理，也不为已接管接口的每个新客机重装。
  短延时仅用于去抖及地址就绪。在当前 Android 16 资格范围内交付；不把
  其他系统版本、OEM 的未验证报告格式或硬件快路径视为已支持。
- 通过现有硬件状态和接口 eBPF 读回后，才启用原有转发、IPv4 SNAT、DNS
  和下游 IPv6 限制。全系统 TUN 自动；全局 App 复用一个开关。Android
  停用下游时撤销该接口自有路由、DNS 和 IPv6 规则；关闭 WBD 共享或
  Stop 后恢复预先保存的硬件加速设置，不重启热点或载体。
- 参考 [VPN Hotspot 的共享状态来源](https://github.com/Mygod/VPNHotspot/blob/master/mobile/src/main/java/be/mygod/vpnhotspot/net/TetherStates.kt)
  和 [逐下游会话](https://github.com/Mygod/VPNHotspot/blob/master/mobile/src/main/java/be/mygod/vpnhotspot/TetheringService.kt)：
  由事件驱动、按接口管理，而不是按加入客户处理。它的硬件加速提示不是
  通用关闭动作。WBD 自己实现并保留原路由/DNS，没有导入其源码、DNS
  代理、IPv6 NAT、系统 VPN、启动热点或其他受限 API。正常系统报告格式
  对照 [AOSP Tethering](https://android.googlesource.com/platform/packages/modules/Connectivity/+/refs/heads/main/Tethering/src/com/android/networkstack/tethering/Tethering.java)
  和 [TetheringConfiguration](https://android.googlesource.com/platform/packages/modules/Connectivity/+/7f5287dbb0c3a82ba745917d8d95d1ac2c27c006/Tethering/src/com/android/networkstack/tethering/TetheringConfiguration.java)。

## 成品和证据

- 产品冻结 `cf3d6e7b0fdc8ed10c92be67dbc947034df6687f`；[双 ABI 原构建](https://github.com/lly8666/wbd-next/actions/runs/50659756240)、
  [原 ARM64 构件](https://github.com/lly8666/wbd-next/actions/runs/50659756240/artifacts/17379498671)。
  原签名 `org.wbdnext.rootclient.h3098tether` 版本 0.3098，
  9016742 字节，SHA256
  `30180b5ce9d2d0c00a5fc3aa4ae96cd15ca0a55a7d0f4e1013436b9d7b2bffa5`。
  独立核对 APK v3、签名证书、原文件清单和两个 AArch64 原生载荷；
  未重打包或重签。版本包名独立，试用前请停止旧版本的 Root 隧道。
- 本地 Root 路由/解析器单测及 [Linux 双下游转发、IPv6 实体规则和撤销](https://github.com/lly8666/wbd-next/actions/runs/50659881159/job/156320073073)
  通过。前一轮 H3097 Android 16 独立覆盖了活动硬件快路径明确不接管、
  现有手选回读和 DNS 策略；不把 H3097 标为 H3098 的自动接管实测。
- [Stock Android 16 原验收回执](https://github.com/lly8666/wbd-next/actions/runs/50659881159/artifacts/17380655001)：
  SELinux Enforcing；普通应用收到真实 Android 初始硬件状态 0。
  两组分别使用全系统 Fixed6/外层 IPv6（Wi-Fi）与全局 App Fixed6/
  外层 IPv4（USB NCM）。测试夹具为隔离下游提供受控 Android 共享报告，
  实际内核 RTM_NEWLINK 事件刷新；App 状态文件未改、不重建隧道。
  报告仍为仅本地时两组保持原共享且无法碰到内层端点，切为已共享后
  两设备通过 WBD 能到内层 10.66.0.1、UDP47/1200 与 TCP6553/EOF；
  报告撤销后恢复原共享，Stop 后仍可访问原共享端点。Wi-Fi 组 DNS
  UDP/TCP 均只到隧道上游；USB NCM 的 CN/全局域名分别到直连/隧道
  上游，两组 AAAA 空答，测试域无意外物理线流量。
- 模拟器无实体 Wi-Fi 射频、USB gadget/厂商硬件卸载；该虚拟下游的
  IPv6 本地正对照本来就不通，不冒充已在 Android 该链路验证 IPv6
  DNS 或阻断。Linux 有独立的双向 IPv6 负例、停后恢复正例。未验证
  客机接管前已打开的旧 socket 原样跨出口迁移，也未验证广播路径
  在每个 OEM 设备上的投递。若真机停在“未接管”，核对共享状态
  与 TETHER_AUTO_ 回执，不改 DNS、握手或 FEC 作为碰运气处理。
