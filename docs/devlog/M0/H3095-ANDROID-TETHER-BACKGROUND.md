# H3095 Android 热点与 USB、托管 DNS 共存和后台常驻

```feature-impact
{"kind":"updated","ids":["android-root-tether"],"reason":"Keep the device and tether DNS owners on separate sockets, reconcile active Wi-Fi/USB downstreams in the Root system scope, and let the user retain the foreground tunnel after removing the app task."}
```

诊断 (27) 到达租约读回和 APP_FAMILY_READY，UID_APPLY 两次失败，
未观察到 SYSTEM_TUN_READY。AOSP 的共享 DNS 服务与旧 WBD 都绑定 53，
独立网络命名空间复现了两种启停顺序的监听冲突；诊断未包含手机上实际
EADDRINUSE，不把机制试验冒充真机证据。

明文 DNS 连接改为独立端口，保持原查询目标及回包来源和端口，不能用
IPv6 NAT 作为通用前提；只使用用户选择的 IPv4 DNS 路径，保留 AAAA
空答、外层 IPv6、外层 TCP/53 以及连接前服务器启动解析的原约束。

后台常驻开关只保留用户已经启动的前台 Root 会话。通知里的 STOP 不改变；
不会自动改电池或开机权限，不会在系统强制停止后偷偷重连。

开发验证独立报告，模拟器和 Linux fixture 不替代实机 Wi-Fi/USB、
OEM 硬件/BPF 转发及后台省电设置的证据。

托管验收分别执行 stock Android 既有 DNS（带独立模拟平台 53 监听）、
Linux 两下游真实转发和设置保存，不用 UI 检查代替实体热点/USB。

源码移植保留老版已核实的 tether ingress 识别和原状恢复；不改写 BPF 程序或 map。
已有物理 HAL 仍运行或无法核实时，本机隧道正常，界面单独说明共享未接管。

## 成品与验收

- 同源产品 `c1f3321d1a785e73d203adf7cc893c4a792e4665`，包名
  `org.wbdnext.rootclient.h3095tether`，版本 0.3095；[双 ABI 构建](https://github.com/lly8666/wbd-next/actions/runs/50648084673)、
  [原始 ARM64 构件](https://github.com/lly8666/wbd-next/actions/runs/50648084673/artifacts/17375600047)。
  `WBD-Root-0.3095-arm64.apk` 8992166 字节，SHA256
  `1af73e34cc49fdc2a1db1757415c96a85607576943f9cd83e3e95c5da00bc47a`，使用官方 apksig 独立验过原 APK v3 与本机 AArch64 载荷。
- [Linux DNS 共同监听](https://github.com/lly8666/wbd-next/actions/runs/50647627502) 实证两个启停顺序、
  IPv4 和 IPv6 入站的 TCP/UDP、只访问 IPv4 上游、AAAA 空答，不使用 IPv6 NAT。
- [stock Android 16 + Linux 双下游](https://github.com/lly8666/wbd-next/actions/runs/50648729741)，
  [Android 原始验收回执](https://github.com/lly8666/wbd-next/actions/runs/50648729741/artifacts/17375491112)：隧道、
  直连、按域名分流三组保持系统缓存更新、同源真实 App TCP/UDP、纯 IPv6 广告 DNS
  现场的本地 A 答案、无意外 IPv6 DNS 查询外发、分流组原 IPv6 TCP 53 外层和
  完整 Stop；独立模拟平台 53 监听在 WBD 前启和后启都通过。
- 两真实 Linux 下游模拟 Wi-Fi 与 USB，无 Android 物理硬件；验证 netd 风格默认
  DROP 顺序、IPv4 数据、IP 分流、下游 IPv6 禁止以及撤销一侧不影响另一侧。
  Android 签名包后台设置开启后能跨重开保存，也能关掉；本轮未测实体手机厂商
  电池管理、任务滑掉后的长驻时长、实体热点/USB 或 OEM 硬件/TCX 路径。
- 之前一轮 stock 试验中 adbd 切换返回 closed，未运行产品 DNS；重试以读回
  UID 0/2000 和 SELinux Enforcing 为准。同一签名原包，不用调整安全状态。
