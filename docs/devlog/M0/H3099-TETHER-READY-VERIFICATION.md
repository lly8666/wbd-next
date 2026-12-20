# H3099 共享转发顺序验收

```feature-impact
{"kind":"none","ids":[],"reason":"Only change the held-connection and earlier-chain test cases, with exact Android 0.3099 product sources unchanged."}
```

先在原 0.3098 的隔离真实 Linux 内核复现“Ready、FIB 已选 TUN，
但更早的同类终止规则导致新 TCP/UDP 不通”。改变测试所用的那两条
精确规则的顺序而不是产品代码即恢复。另一个已接管前 UDP 流
出现旧 socket 不通/新 socket 可用；第一轮 conntrack 筛选没有
看到可核实旧条目，不能把该轮当作已定位 NAT 根因。

本轮 stock Android 16 使用真实 Linux 对端、真实 Android 内核与
普通客户 socket。测试自有下游模拟 Wi-Fi 与 USB 类型，增加前置
终止链后，明确手选接口的 0.3099 路径仍需证明 IPv4、DNS、后续
客户、准确撤销和计数；不会调用真实设备或声称覆盖厂商快路径。
