# H3111 Windows 客户端可选虚拟交换机出口

```feature-impact
{"kind":"updated","ids":["windows-uplink-setup"],"reason":"Integrate the existing supported headless Hyper-V configurator and an opt-in WBD-local upstream adapter into the Windows portable client, with a stable new client-owned undo record."}
```

- 使用入口为「网络 → 虚拟交换机配置／注销」。已有外部交换机支持只读选用；也可在断开后手选 Wi-Fi / 有线物理网卡，走同一 H3109 PowerShell 配置、检查和回滚路径，然后选用宿主 vEthernet。
- 不选择时保持原来的系统自动出口；直接选回自动不会拆交换机。选择存宿主接口 GUID，而不是可变化的 ifIndex。原生客户端只约束本身新会话的物理选路、启动 DNS 和已有的直连选路，不改 Windows 默认路由优先级，不增加数据面工作，也不改变 TLS、认证、FEC、MTU 或普通应用 IPv6 保护。
- 从这版起，内置工具独占固定路径 `HKLM\SOFTWARE\WBD-Windows-Client-Uplink` 下的版本 2 事务。Windows 重启、替换便携目录或升级客户端都保留记录；后续版本应兼容此键、身份字段和阶段。与旧独立工具的记录隔离，不扫描或迁移历史交换机。读到已存在的外部交换机仅借用，不接管所有权。
- 断开或退出 WBD 只释放隧道。专用外部交换机直到用户本机确认「注销／恢复网卡」才释放，复用原事务比对 ID、所有权标记和原物理网络恢复；没有记录或只是同名不会注销。
- 实际 Windows Home、实体 AX200、无线桥接的双向业务和物理断网恢复不由托管机内的交换机测试代替。专业版不需要额外的图形管理器；缺核心功能时只按 H3109 路径提示启用其缺项。

## 宿主路由的第一份实际回执

[Windows Actions 50816350184](https://github.com/lly8666/wbd-next/actions/runs/50816350184) 在 Windows Server 2025 x64 用两张隔离
Internal vEthernet 测得自动走 ifIndex 21，手选走 ifIndex 27。IPv4、IPv6、直连解析选路均通过，两张实验接口已移除，默认路由不变。
同次运行也通过 20 个网络事务和 14 个 Hyper-V 启用夹具。该次打包未开始，因为 CI 用相对路径取回执失败；保留为实测原记录，不计为交付包通过。
