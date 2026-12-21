# H3103：热点 DNS 只接所选接口上的 DNS

未交付：Android 16 同工况完整 A 查询回程未通过，保留这个实验记录而不把
阶段回执当作完整业务。H3104 退回既有本机表与生命周期，只给原选择器加 DNS
协议和端口约束；不要把 H3103 测试 APK 作为修复包。

```feature-impact
{"kind":"none","ids":[],"reason":"Bug fix: scope WBD hotspot DNS delivery strictly to managed ingress and DNS port; restore ordinary marked downstream data without changing sharing settings or server transport."}
```

现场 0.3102 的两次有效 ICMP 见证都在进 WBD mangle 前已带同一 DNS 位，
且原始目的地址未改写便命中本机 INPUT，未经过 FORWARD/SNAT。未见该轮
TCP/UDP 专用探测；不从现场 ICMP 推断三协议都已复现或声称知道谁写了该位。
旧导流把仅看该位的 8393 发向本机，不应把共享的系统标记空间当成 WBD 专属。

新系统 DNS 不再部署这两个 IPv4/IPv6 裸标记规则，历史磁盘记录仍用旧形态精确
回收。IPv4/IPv6 给每个已接管 Wi-Fi/USB 槽使用独立的本地 DNS 路由和四个
NETLINK 选择器：实际入口接口、指定 DNS 位、TCP 或 UDP、目的端口 53，
IPv4 额外核对客户机网段。不清除或覆盖其他系统组件设置的标记。正常
TPROXY 不修目的地址和端口，现有监听、按域名分流、隧道/物理 DNS、防泄漏
和 AAAA 行为仍走现有模块。未选择的共享接口和手机本机 DNS 不借用该槽。
接口消失、停止和异常恢复只删除旧 journal 指向的自有确切状态。不改共享数据
转发、外层 IPv6、应用 IPv6 边界、DNS 上游语义、认证、协议、FEC 或服务端程序。

验收：Linux 注入真实标记，先复现旧路径进入 INPUT、未转发，再验证相同标记
下 IPv4 ICMP/TCP/UDP 往返 TUN；只允许已选的 IPv4/IPv6 DNS53 进入本机，
未选接口、非 53 以及普通 IPv6 继续按原策略，并覆盖升级和接口撤回清理。
Android 16 使用同源签名包和隔离自有服务端同时对照普通业务、Wi-Fi/USB、
域名分流、DNS 与规则撤回。真机未回执前不写“实机已通过”。
