# H3107 Android 切网自动重连与分享 Full Cone

```feature-impact
{"kind":"updated","ids":["android-root-client","android-root-tether"],"reason":"Unify Android default-network recovery into an event-driven 5s/3/30s window and add opt-in IPv4 UDP endpoint-independent sharing NAT using scoped kernel maps."}
```

承接 0.3106 实验集成分支。不改原外层握手、认证、DNS 规则或 IPv6 业务边界。

- 旧的前台或后台任一开启，迁移为一个「切网自动重连」设置。新默认实体网络
  就绪后 5 秒才允许第一次尝试，包含等待的 30 秒内最多三次。
  换到另一个就绪网络/路径会撤掉旧计时，手动停止也撤销；不绕过旧 owner
  完整停止，不重试认证、Root 拒绝等永久性错误。
- 「设置 → 热点 / USB 共享 → 共享 Full Cone NAT」默认关，提前开启不会启动共享，只作用于 Root 实际接管的 Wi-Fi 或 USB
  下游发往已认证 TUN 的 IPv4 UDP。首次新映射走既有的分配队列，
  后续连接使用内核 NAT 与带超时的查找表。只从 TUN、已分配租约接收回包，
  仅给已有活动映射开放其他对端；排除 DNS 和绕过隧道的流量。
  关闭时按原始五元组和内核 ID 撤掉该功能的独有 UDP 状态，不清空系统表。
  有 nftables 时优先内核映射。Android GKI 若没有 nftables，使用已有 iptables
  SNAT/DNAT 与连接跟踪；也只把初次映射带入分配队列，确认的包走内核。
  两条后端都不可用时提示并保留普通共享 NAT。不会替用户打开服务端 Full Cone。
