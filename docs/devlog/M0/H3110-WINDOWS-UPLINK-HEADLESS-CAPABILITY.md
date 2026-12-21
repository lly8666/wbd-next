# H3110：Windows 版本与无 Hyper‑V 图形管理器资格

H3109 产品保持 `b685df77fb3ed706e84d10eeb32a91f717865f4a`。本轮只增加隔离资格脚本、Actions 和本记录，不改小工具、驱动、WBD 协议或用户主机。问题是能否在无管理器的 Pro 上配置宿主外部交换机，以及 Home 能否由公开的计算／网络 API 达到同样结果，而非 Windows 是否有某个 DLL。

## 使用结论

1. **Pro 没有 Hyper-V 图形管理器不构成阻塞。** 核心平台、VMMS 与 PowerShell 模块已经就绪时，H3109 现有入口可直接用 `New-VMSwitch` 配置指定网卡并启用管理 OS 共享，不重新启用任何 Windows 功能。核心平台未启用时，当前工具仅在用户确认后启用原生缺项；这些可选组件往往随系统提供，不等于当前已启用，可能需手动重启。PowerShell 模块缺失但本机 VMMS 已有时，WMI 是公开备选，但本轮不替换既有模块、事务和回滚。
2. **Home 只验证了本工具分支。** Core、CoreN、CoreSingleLanguage 使用同一 H3109 的 `Invoke-WbdUplink -Operation InspectHyperV` 测试，VMP 即使存在也不产生安装计划。没有改版本注册表，没有开启 Home 隐藏组件，没有获得实际 Home 宿主的外部交换机证据。微软支持文档将 Home 的 VMP/WSL 2 与不支持的完整 Hyper-V 角色分开。
3. **HCS 不负责创建宿主外部网络。** 它控制 VM/容器，网络资源由调用方另配。HCN 是公开的网络 API，Transparent 确可针对特定网卡创建容器外部交换机；`HcnCreateNetwork` 成功只代表一个对象，并不等价于物理 Wi‑Fi 桥、默认路由、宿主处于正确网络隔间的 vEthernet 和 WinXDP/WBD 的收发都正常。Azure 上微软不支持容器 Transparent 网络的真实对外场景，因此不能用托管 Actions 代替实机。
4. AX200 实际资格仍应保留选定物理 GUID、桥和交换机的关联、宿主 vEthernet 选路、WinXDP Generic 的实际 WBD 自有端点双向收发，以及仅撤销工具自有资源的恢复证据。未确认真实 Home 支持和已禁用的 Pro 平台启用／重启流程。不把 H3109 工具提示的可用性当业务通过。

## 精确运行

- [H3110 基线 50799360011](https://github.com/lly8666/wbd-next/actions/runs/50799360011)，源码 `df2633dec43d96fe880b12151b823563401b01fc`。两台镜像分别执行 14 个原有测试和 7 个补充 SKU/能力夹具；前一轮 `50799068824` 是 CPU 模拟函数名漏写所致的夹具失败，保留，不视为产品故障。
- [Server 2025 x64 回执 17437786234](https://github.com/lly8666/wbd-next/actions/runs/50799360011/artifacts/17437786234)：实际 **Windows Server 2025 Datacenter / 26100 / x64**。Hyper-V 角色和 PowerShell 模块已装，VMMS/HNS/vmcompute 已运行，图形管理组件 Disabled，`virtmgmt.msc` 不存在。H3109 入口 Ready；用 PowerShell 建 Internal 并读到宿主 vEthernet、直接 WMI 建无端口交换机、公开 HCN 建 Private，三种均实际创建、读回和清理，默认路由不变。
- [Windows 11 ARM64 回执 17437725233](https://github.com/lly8666/wbd-next/actions/runs/50799360011/artifacts/17437725233)：实际 **Windows 11 Enterprise / 26200 / ARM64**，并非 Home/Pro/x64。平台和管理器起初已装，三条本地入口同样通过。
- [移除 GUI 复测 50799887934](https://github.com/lly8666/wbd-next/actions/runs/50799887934)，源码 `253efc8e2d237c0c0c34af32d06e6d3b672034c4)，[回执 17437880332](https://github.com/lly8666/wbd-next/actions/runs/50799887934/artifacts/17437880332)。仅在一次性 Windows 11 Enterprise ARM64 上，通过 DISM 临时禁用 `Microsoft-Hyper-V-Management-Clients`。读回 Disabled 且管理器文件不再存在；Hypervisor、Hyper-V Services、PowerShell 管理模块仍为 Enabled，小工具 Ready，实际 PowerShell Internal 宿主 vEthernet、WMI 无端口和 HCN Private 三项再次通过。结束前恢复 GUI（Enabled、文件在），默认路由不变，没有发生重启。

- [HCN Transparent 对照 50800453057](https://github.com/lly8666/wbd-next/actions/runs/50800453057)，源码 `1e13097c3fcbafaaa50d48707a9e04f6d2020383)，[回执 17438185955](https://github.com/lly8666/wbd-next/actions/runs/50800453057/artifacts/17438185955)。测试独占的 Internal vEthernet 有真实 ifIndex/GUID，但无默认路由与上游地址。公开 HCN 指定其别名及 GUID 后返回 `0x803B0006 / HCN_E_ADAPTER_NOT_FOUND`；对同一网卡调用 H3109 的 `New-UoSwitch` 也被 Windows 拒绝（`Sequence contains no matching element`）。两者都没有生成外部交换机，实验对象已清理、默认路由不变。该软网卡未通过正控制，所以这是**夹具边界**，不是 HCN 无法用于合格物理网卡的反证；没有把绑定失败改成对 Active 默认网卡测试。

## 参考

- [Hyper-V 角色与 Home 限制](https://learn.microsoft.com/en-us/windows-server/virtualization/hyper-v/get-started/install-hyper-v)、[WSL 2 VMP 子集](https://learn.microsoft.com/en-us/windows/wsl/wsl2-faq)
- [外部交换机与 ManagementOS 的 PowerShell 配置](https://learn.microsoft.com/en-us/windows-server/virtualization/hyper-v/get-started/create-a-virtual-switch-for-hyper-v-virtual-machines)、[WMI 交换机服务](https://learn.microsoft.com/en-us/windows/win32/hyperv_v2/msvm-virtualethernetswitchmanagementservice)
- [HCS 资源边界](https://learn.microsoft.com/en-us/virtualization/api/hcs/overview)、[HCN 公开规范](https://learn.microsoft.com/en-us/windows-server/networking/technologies/hcn/hcn-top)、[微软实现的 HCN 网卡约束](https://github.com/microsoft/hcsshim/blob/main/hcn/hcnpolicy.go)
- [Azure 容器 Transparent 边界](https://learn.microsoft.com/en-us/virtualization/windowscontainers/container-networking/network-drivers-topologies#transparent-network-driver)、[GitHub 托管 Windows 跑在 Azure](https://docs.github.com/en/actions/concepts/runners/github-hosted-runners#cloud-hosts-used-by-github-hosted-runners)
