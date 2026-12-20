# H3099 Android 共享 Ready 但客机不通

```feature-impact
{"kind":"updated","ids":["android-root-tether"],"reason":"Restore the actual old IPv4 rule priority when a sharing interface is explicitly selected and distinguish installed rules from observed forwarding."}
```

私有 0.3098 Android 16 报告：两次共享都达到 Ready，其中一次有
Root 自动发现。这个事件仅代表已写入自有规则；DNS 事件未区分手机
和客机，不能确认客机已通网。暂不认定任何 OEM 实机根因。

老分支 `1a681f159fbd6eb2bccb9502c76ba415a4ea3aa2` 的兼容差别不止
手选接口：精确的两条 IPv4 FORWARD 及一条租约 SNAT 插到链首。
0.3098 的手选只提供接口种子，仍用自动规则顺序，识别不到已知
tetherctrl 跳转时就会追加。在隔离内核实测前置终止链时，路由和规则
都存在但新 TCP/UDP 不通，仅回放老版精确顺序即可恢复。该复现不等于
证明用户手机一定用了同一 OEM 链。

新版仅在明确手选的实际共享接口上恢复老版 IPv4 顺序，承认该接口
到/从 WBD TUN 的转发优先；默认自动行为不静默变更。保留既有管理
DNS、下游 IPv6 阻断、外层 IPv6、FEC、建链和认证。未重置
conntrack，不扩展转发接口、客户范围或普通 App 权限；规则精确删除
方式与原恢复日志兼容。连接时只读 FIB，撤销前采样既有 FORWARD 和
SNAT 计数，不插额外计数规则、不发送探测包、不采集地址、MAC 或 payload。

## 成品和验证

- 产品冻结 `0a77172055591ee4ba6047c040fbc9988015219f`，[双 ABI 构建](https://github.com/lly8666/wbd-next/actions/runs/50662327369)、
  [原 ARM64 APK 构件](https://github.com/lly8666/wbd-next/actions/runs/50662327369/artifacts/17381150280)。
  包名 `org.wbdnext.rootclient.h3099tether`、版本 `0.3099`，
  9029030 字节；SHA-256
  `4da8cad26d7ed8232a5848951a9e08b322ce172ac61cfe1ae06543f0954efcc5`。独立核对原签名 v3、已签清单和原生 AArch64 载荷，未改包。
- [Linux 原规则验收 50662731427](https://github.com/lly8666/wbd-next/actions/runs/50662731427/job/156328917409)：
  先复现自动转发项存在但早期终止链拦住新 TCP/UDP，再用原生
  0.3099 手选配置恢复真实业务及去回程/SNAT 读回；下游 IPv6
  独立有正反向负例与撤销正例。释放占用并从同版日志恢复时不需要
  保存排序标记，系统旧链和正常直连未改变。
- 另组真实 Linux 对照：保持**同一** UDP socket，切换前确认
  Android 类似的标准 MASQUERADE 旧映射；切换后第一包超时、
  内核自主删除旧映射，第二包和新流均经 WBD。未改连接表，
  此机制不能解释这份手机报告里的持续不通。
- [Android 16 受控实际 WBD 业务回执](https://github.com/lly8666/wbd-next/actions/runs/50662480624/artifacts/17381305593)：
  真实内核及未改 Linux WBD 对端。全局 App Normal Off/外层 IPv4 在
  模拟前置厂商链时，自动规则 Ready、FIB 指向 TUN，但 IP 字面量延续失败；
  仅切换同一 Android 下游（USB NCM 类型夹具）的手选旧版顺序，不重连，
  即恢复 10.66.0.1、UDP47/1200、TCP6553/EOF、后来客机的转发及
  配置的分流 DNS。全系统/外层 IPv6 的 Wi-Fi 自动 Fixed6 亦通过。
  两组 A 来自各自正确 IPv4 DNS 上游、AAAA 空答、有效去回程/SNAT
  计数，与撤销和恢复原共享一并通过。
- Android 夹具无实体 WLAN/USB 或厂商卸载；它的下游本地 IPv6 未能建立
  正对照，不能据此声称 Android 端 IPv6-DNS 或实体手机已验证。真实
  IPv6 阻断和撤销正例来自独立 Linux 命名空间。实机试用用一个新的
  客机 ping；若仍失败，先停止再导出自有计数。不改测站的局域网或
  无关厂商规则，不替换之前的 DNS 防泄露路径。
