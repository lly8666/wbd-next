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

## 成品与复测

- 交付源码 `2938d9a75057501c821f0e39b14f39915af95d79`；[Windows 打包 50817245731](https://github.com/lly8666/wbd-next/actions/runs/50817245731)，[原构件 17444038160](https://github.com/lly8666/wbd-next/actions/runs/50817245731/artifacts/17444038160)。`WBD-Windows-x64-H3111-uplink.zip`，13422668 字节，SHA-256 `97009a23301ed2ddeccfa2b9993320e36c6640aee8341048b2d073115dd6f897`。逐项复算 ZIP 清单；Windows x64，WBD EXE/DLL 未签名，随包 Wintun DLL、WinXDP 驱动和目录签名在 Windows 读回有效。`xdpapi.dll` 有嵌入证书，但此 runner 的独立 Authenticode 查询为 `UnknownError`；核对原版 Microsoft WinXDP 1.4 NuGet 内容字节完全一致（SHA-256 `ab46839602f00486c50f76a3902ec984489288c283f2d6167e5c319d73b4a291`），没有替换或重签，下面实测已加载 WinXDP 收发。
- 同一打包通过 WinForms 463 项及配置工具原生只读烟测；Windows PowerShell 20 个事务测试、14 个 Hyper-V 测试通过；实测两张隔离 vEthernet 的 IPv4/IPv6 与直连 DNS 路径选择、移除和原默认路由不变。测试夹具不代表真实外部 Wi‑Fi 上联。
- [同一 ZIP 的原生业务 50817430523](https://github.com/lly8666/wbd-next/actions/runs/50817430523) / [原回执 17445217616](https://github.com/lly8666/wbd-next/actions/runs/50817430523/artifacts/17445217616)：测试源码 `a274831e3a926f20b1dfc62287f5bef6b0801b15`，已验证的 Linux 测试端 `0dcc8b0b4e0957bff367bed831cd64d398d15d7a`。以常规 Normal Off 在 Windows/Wintun/WinXDP 上按所选 GUID 实际走 WSL vEthernet ifIndex 22，认证、核心收发、双向 TCP/UDP 和两端 Stop 通过。没有在用户主机安装、创建交换机或改网；实体 AX200、真实 Home、实体外部交换机还原未测。
