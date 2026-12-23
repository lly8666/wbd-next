# H3130：可选的专用私网 TCP 互访

```feature-impact
{"kind":"updated","ids":["private-peer-tcp"],"reason":"Opt-in private IPv4 TCP through the existing authenticated TUN and the OS TCP stacks, with platform configuration. Ordinary outbound TCP, TLS, FEC, DNS, replay and record formats are unchanged."}
```

- H3129 真机内核夹具显示 UDP/ICMP 已通，TCP 在接收端被原分流状态机拒绝。打开目标端一个分支不足，因为回程也经过服务器同样的分流入口。
- 默认关闭。管理员为同一组受信任设备使用专用 `10.66.0.0/15`；Linux 服务端配置 `"private-peer-tcp": true`（CLI `--private-peer-tcp`），例如隧道地址 `10.67.0.1/15`、自动池 `10.66.0.0/16`。它不是多租户访问控制产品：只在这个受信私网启用。
- Linux／Windows 客户端用 `--private-peer-tcp`，Android Root 的服务器设置有对应复选框。保留原证书验证和服务端签发的 /32 前提；Windows 使用不分流。普通主机路由/防火墙仍生效。裸 Linux 客户端按现有方式确保这一专用网段经自身 TUN；Linux 服务端保留已有 IPv4 forwarding 配置。
- 私网 TCP 继续走原认证数据帧、原租约源校验和系统 TUN。接收只交付发往本机 /32 的包。同一服务器对其专用 TUN 加入一个普通转发来源限制，不允许其它网卡转入该私网 TCP，不开放物理接口或覆盖主机防火墙。非私网 TCP 保留现有加速状态机。
- 同源 Actions 复用 H3129 双端夹具：两端都 Ready，确认双方到服务器、A↔B、服务器→客户端的 HTTP、UDP、ICMP，验证 A↔B HTTP 保留对方的原地址并检查停止清理。Windows/Android 构建或设置验收与实际联网分开记录。本记录初始化时真机及此新来源业务均未测。
