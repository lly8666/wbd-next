# H3109 Windows 上游工具：HCN 只读能力检查与物理网卡恢复

```feature-impact
{"kind":"updated","ids":["windows-uplink-setup"],"reason":"Discover public HCN capabilities without bypassing Home SKU, and recover the exact owned physical IPv4/IPv6 bindings after a verified owned external-switch rollback or exit."}
```

## 为什么不能拿 HCS 代替 Home 外部交换机

[HCS](https://learn.microsoft.com/en-us/virtualization/api/hcs/reference/apioverview) 的职责是运行与管理虚拟机或容器；
[HCN](https://learn.microsoft.com/en-us/windows-server/networking/technologies/hcn/hcn-top) 管网络和端点。
据微软[安装说明](https://learn.microsoft.com/en-us/windows-server/virtualization/hyper-v/get-started/install-hyper-v)，Windows 10/11 Home 不能安装 Hyper-V 角色。
Home 可以使用 WSL 2 所需的[虚拟化子集](https://learn.microsoft.com/en-us/windows/wsl/wsl2-faq)。
但是 [HCN 网络创建](https://learn.microsoft.com/en-us/virtualization/api/hcn/reference/hcncreatenetwork)、
[Windows 容器二层网络](https://learn.microsoft.com/en-us/virtualization/windowscontainers/container-networking/network-drivers-topologies)
与支持 [AllowManagementOS 的外部交换机](https://learn.microsoft.com/en-us/windows-server/virtualization/hyper-v/get-started/create-a-virtual-switch-for-hyper-v-virtual-machines)
是不同接口和能力。找到虚拟网卡、NAT、WSL 或容器网络不能证明在 Home 上可配置 AX200 的宿主直连路径。

新工具可调用微软公开的 [HCN 枚举](https://learn.microsoft.com/en-us/virtualization/api/hcn/reference/hcnenumeratenetworks)
与[查询网络属性](https://learn.microsoft.com/en-us/virtualization/api/hcn/reference/hcnquerynetworkproperties)，只显示类别和数量，
不建计算系统、网络、端点，不更改服务或 Windows SKU。支持的系统仍使用 H3094 的外部交换机及宿主 vEthernet；
家庭版只检查，不强拓宽权限，不把容器网络当作 WBD 外部路径。

## 恢复行为

- 正常关闭可以保留网络配置给 WBD，或明确选择撤销再关。自动配置失败和手动撤销走同一事务。
- 借用的交换机永不删除。专用交换机按 ID、随机 Notes 标记、外部连接读回及原宿主网卡校验；
  若已有其它 VM、宿主网卡或手工 IP/DNS/路由等变更，不覆盖或强删。
- 专用交换机消失后先等待 Windows 自行恢复。若仍缺失，仅在原物理 GUID 匹配、没有其它桥接、
  配置仍是正常 DHCP/RA 时，恢复本次确实从启用变为禁用的 IPv4/IPv6 绑定。只在有原 DHCP 证据时
  向同一网卡续一次租约。不重置网络、不重启/启用网卡、不卸载 Hyper-V，不修改其它接口。
- 不确定或读回不正常时保留日志，可重复撤销检查，不重复续租。H3094 旧事务没有绑定快照，
  只使用准确归属的旧撤销，不猜测应启用的绑定。

验收：Windows PowerShell 5.1 的模拟事务含成功、前后失败、重复撤销、保留他人改动、网络未恢复、
旧事务和 Home 的端到端入口限制；构建并运行 WinForms 只读资格检查、公开 HCN 原生只读与 WinXDP
非法参数对照。不用 hosted Windows Server 代表 Home，或把 WinXDP 绑定代表真实数据收发。
