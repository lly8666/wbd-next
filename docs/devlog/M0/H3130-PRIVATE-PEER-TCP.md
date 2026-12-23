# H3130：可选的专用私网 TCP 互访

```feature-impact
{"kind":"updated","ids":["private-peer-tcp"],"reason":"Opt-in private IPv4 TCP through the existing authenticated TUN and the OS TCP stacks, with platform configuration. Ordinary outbound TCP, TLS, FEC, DNS, replay and record formats are unchanged."}
```

- H3129 真机内核夹具显示 UDP/ICMP 已通，TCP 在接收端被原分流状态机拒绝。打开目标端一个分支不足，因为回程也经过服务器同样的分流入口。
- 默认关闭。管理员为同一组受信任设备使用专用 `10.66.0.0/15`；Linux 服务端配置 `"private-peer-tcp": true`（CLI `--private-peer-tcp`），例如隧道地址 `10.67.0.1/15`、自动池 `10.66.0.0/16`。它不是多租户访问控制产品：只在这个受信私网启用。
- Linux／Windows 客户端用 `--private-peer-tcp`，Android Root 的服务器设置有对应复选框。保留原证书验证和服务端签发的 /32 前提；Windows 使用不分流。普通主机路由/防火墙仍生效。裸 Linux 客户端按现有方式确保这一专用网段经自身 TUN；Linux 服务端保留已有 IPv4 forwarding 配置。
- 私网 TCP 继续走原认证数据帧、原租约源校验和系统 TUN。接收只交付发往本机 /32 的包。同一服务器对其专用 TUN 加入一个普通转发来源限制，不允许其它网卡转入该私网 TCP，不开放物理接口或覆盖主机防火墙。非私网 TCP 保留现有加速状态机。
- 同源 Actions 复用 H3129 双端夹具：两端都 Ready，确认双方到服务器、A↔B、服务器→客户端的 HTTP、UDP、ICMP，验证 A↔B HTTP 保留对方的原地址并检查停止清理。Windows/Android 构建或设置验收与实际联网分开记录。本记录初始化时真机及此新来源业务均未测。

## 同源验收

- 产品源码 `27e05d93c0458f1e65d7f37dffc71cc83ef02b05`；[Actions 51331610042](https://github.com/lly8666/wbd-next/actions/runs/51331610042) 3/3。首次运行的组装声明哈希滞后、Android 原生误带桌面探针，未进入网络测试；第二轮修正源锁与编译参数后重跑，产品逻辑不变。
- [Linux x64 实测](https://github.com/lly8666/wbd-next/actions/runs/51331610042/job/158579983631)：两个客户端完成认证、都保持在线，取得 `10.66.70.83/32` 和 `10.67.0.42/32`。A↔B、A/B→服务端、服务端→A/B 六方向的 HTTP/TCP、UDP 回显和 ping 18/18 通过。可对应的服务器 TUN 入/出头相同，A/B 两边 HTTP 监听各自看到对方真实源 IP；不使用服务端源地址代理。专用来源规则已核验，停止后规则、三个原生进程、自有 TUN 和命名空间均清理。私网范围与禁用时两个 Rust 单测也通过。
- [Windows x64](https://github.com/lly8666/wbd-next/actions/runs/51331610042/job/158579983183)：真实 CLI 源锁组装、Go 客户端编译和 Rust Windows 原生代码编译均通过，仅编译。Windows GUI 未新增开关。
- [Android](https://github.com/lly8666/wbd-next/actions/runs/51331610042/job/158579983752)：整套 Java 编译、配置保存/恢复与实际 Go 参数测试、Android ARM64 Rust 编译检查通过。Windows 和 Android 的完整建链互访、实体设备、其他模式、性能不作通过声明。
- [原始回执](https://github.com/lly8666/wbd-next/actions/runs/51331610042/artifacts/17662158397)，`receipt.json` SHA-256 `ee91f7a8e8717da5dc1fe9970c448b89ceb172206d5cc960e8ab4fad3d0ad569`。
