# H3102：热点客户机入站到转发的单次定位

```feature-impact
{"kind":"none","ids":[],"reason":"Add a bounded opt-in Android hotspot/USB forwarding observation, with no changes to routes, packet verdicts, protocol or DNS policy."}
```

把同一批固定探测分段：热点接口上的 IPv4 raw 入站首尾、mangle 入站首尾、实际
INPUT、FORWARD 及 WBD TUN 出接口，并在 INPUT/FORWARD 保留 conntrack 原始元组
对照。只计 WBD 私有对端 10.66.0.1 的 ICMP Echo 和 TCP/UDP 31802；普通业务
不匹配。ICMP 在 mangle PREROUTING 末端核全部 fwmark 位；同一窗口只在每一位
一致时才按实测标记重放一次 IPv4 输入查询。原始值仅留在进程内，只导出
零/包括 DNS 位/其他标记和查询结果。TCP/UDP 分别记录实际 DNS 位见证，
不冒称得到了它们的全部标记。邻居、地址、用户载荷、规则和 NetID 均不导出。

不是所有早停都等于 DROP：同一表的早期 ACCEPT 也会跳过该表尾部；下一表
仍可能命中。raw 命中但后段没命中，只缩短区间，不输出厂商规则或内核丢包
原因的猜测。系统 IP/RPF/策略等累计计数只作本次共同窗口的线索，不归到一包。
路由、DNS 防泄漏、原生外层 IPv6、客户机 IPv6 边界、认证和 FEC 都不改。
原来不勾记录就不安装观察规则，记录结束精确撤回自己的条目。

客户机先按原故障设置运行，不换 FEC、不切自动/手动。打开设置中的“一次共享路径
记录”，连接后等共享路由已安装。Windows 客户机可用一条 PowerShell 命令发三
种探测。实机 TCP/UDP 只用于看有没有进入内核阶段，不能把未部署测试端口回应
当成业务故障；独立 CI 的私有监听器验证实际 TCP 和 UDP 回应。发完即停止并
导出一份原有安全诊断。不要求对照旧 APK，不改服务器。

预期实验：真实 Linux 核验现有早期 DROP、早期 ACCEPT、同位标记本机接收、
无标记 DNAT 改投 INPUT、健康三协议和规则回收；受控 AVD 对同源 APK 验证
正常业务和导出的阶段兼容，不代表厂商真机故障判定。
