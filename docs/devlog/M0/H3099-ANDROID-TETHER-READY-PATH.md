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
