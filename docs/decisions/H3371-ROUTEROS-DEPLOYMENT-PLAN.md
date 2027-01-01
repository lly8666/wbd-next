# H3371 RouterOS 容器部署与运维配置方案

版本：H3371，产品源码 `0af1e173324824fc828619a72651c3af095c7737`。本文是用于自有/获授权 RouterOS 环境的部署设计与验收清单，不是可以直接导入、对公网开放的生产脚本。

## 1. 结论与适用范围

建议使用最新版共用 Rust TCP/FEC/资源生命周期核心，加上独立的 RouterOS 网络接口适配层。不要恢复老版 TCP splice 或额外 BBR 侧车，不修改 ROS 固件，也不修改现有路由器的防火墙默认策略。

| 能力/平台 | 当前状态 |
|---|---|
| CHR x86，ROS 7.24.7，实际内核 5.6.3-64 | 已验证 |
| Normal Off、Normal FEC1、Game4 FEC1，真实应用及 Stop | 3/3 PASS |
| 现行 Linux 默认 AF_XDP 接口 | 此 CHR 实测不支持（errno=97） |
| 现行内存策略、TUN、双 Rust TCP | 有实际启动/业务 readback |
| 容器独立兼容后端 | 测试已验证；尚未正式发布独立生产配置接口 |
| RouterOS ARM64/IPv6/全部 FEC 档位 | 尚未验证 |
| 满速吞吐/单位外层 CPU | 尚未验证；免费 CHR 限制每接口输出 1Mbps |

每个已通过场景含 9 条 TCP 连接（其中 8 条并行），上传 262,144 字节、下载 720,896 字节，校验双方实际 SHA256、半关闭、UDP 回显和所有者正常退出。详见 [53010889794](https://github.com/lly8666/wbd-next/actions/runs/53010889794)。

**发布门槛**：当前代码中的隔离测试选项不能作为用户生产参数。正式上线前必须提供受支持的生产后端接口、对应架构的独立容器发行包、检验清单和真实目标设备验收。不能将普通 Linux ARM64 压缩包直接视为已验证的 ROS ARM64 镜像。

## 2. 推荐拓扑

```text
受授权客户端（可信网络或已有合规 VPN）
                  |
          ROS 现有防火墙和路由
                  |
       独立容器网段（内部 VETH）
                  |
        现行 WBD 服务端容器
     认证 / Rust TCP / FEC / TUN
                  |
         ROS 明确允许的目标网络
```

- 容器单独使用一个非冲突的私有子网；不要把它与 WAN 或管理口组成同一二层网络。
- 优先普通三层路由，在确有需要且经过批准时由 RouterOS 管理地址转换。保留连接跟踪、访问控制、系统管理网段和既有默认路由。
- 管理界面、容器控制、文件传输和日志只通过可信管理网络访问。首轮验收不对全互联网开放服务。
- 博弈性能以同一业务负载比较，不能通过关闭审核、认证、防火墙或路由器必要功能获取看似更高的吞吐。

## 3. 配置表（示例值，部署前按目标设备填写）

以下是配置清单而非 RouterOS 导入脚本。示例私有网段须先核对不与已有 LAN、VPN、租约或出口网络冲突。

| 项目 | 建议初始值/约束 |
|---|---|
| 镜像身份 | H3371 精确源码、对应 ISA、生产构建、SHA256 与清单；正式镜像未交付 |
| 容器名 | `wbd-h3371` |
| 独立 VETH | `veth-wbd` |
| 独立 IPv4 容器网段 | 例如 `172.30.65.0/24` |
| RouterOS 内部网关 | 例如 `172.30.65.1` |
| 容器固定地址 | 例如 `172.30.65.2` |
| 服务绑定 | 只绑定容器专用接口和地址 |
| 服务访问来源 | 明确的授权客户端网段；先不开放 WAN |
| 目标访问范围 | 仅批准的业务网络；不得成为未授权转发入口 |
| DNS / NTP | 使用目标设备批准的可信解析器和时间源 |
| 证书及用户认证 | 独立持久化配置，首次部署生成新凭据，不复用实验夹具凭据 |
| CPU | 首轮不强绑单核；保留 ROS 路由和管理处理能力，逐核监测 |
| 内存 | 首轮建议试验 VM 2GiB（与已通过实验一致）；实际设备依据可用内存调整，不是最低硬件要求 |
| 存储 | 独立外置磁盘目录；建议至少 1GiB 可用空间作为初始部署预算，实际按镜像展开、日志和回滚空间核算 |
| 启动策略 | 先手动启动，完成多次停止/重启验收后才启用设备开机自启 |
| 日志 | 首轮保留容器与 ROS 错误日志；稳定后限制日志保留量，避免持续写路由器闪存 |
| MTU、FEC、调度 | 先复用当前版本已验证默认；按实际网络测量，不为 ROS 固定改写全局参数 |

当硬件带宽与 CPU 不匹配时，优先减少无必要的复制和跨层处理，不通过改变认证/网络策略换取吞吐。

## 4. 发行包和持久化内容

建议最终分开供应 x86_64 和 ARM64 两份独立镜像。x86_64 先完成正式容器发布；ARM64 必须在实际匹配 ROS 设备或可验证架构上重跑代表工况。

```text
release/
  image-<architecture>.tar
  manifest.json
  SHA256SUMS
  SOURCE
  LICENSES/
  README-ROS.md
config/                  # 由部署者在设备上独立配置
  service-settings       # 正式发行版文档所支持的参数
  authentication/        # 不包含可复用的默认口令，外部持久化
  tls/                   # 真实证书与受保护私钥
logs/                    # 可轮换，不进入镜像
rollback/                # 上一份已验收的镜像及对应配置版本
```

发行包不内嵌密钥、真实用户数据、测试凭据或测试探针。清单应至少含源码 SHA、构建时间、目标 ISA、动态库 ABI、原生组件哈希和镜像整体哈希。已有精确 x86 生产构建是 Actions artifact 18344002430，但它不是正式的 RouterOS 容器发行包，不能直接承诺商业上线。

## 5. 设备上线前只读检查

在自有设备的 RouterOS 终端运行以下只读命令，确认版本、架构、容器、存储及原有网络边界。无需提供账号密码，也不导出敏感配置。

```text
/system/resource/print
/system/package/print
/system/device-mode/print
/disk/print
/interface/veth/print detail
/container/print detail
/ip/address/print
/ip/route/print
/ip/firewall/filter/print stats
/ip/firewall/nat/print stats
```

确认：

1. RouterOS 支持且已安装对应 container 包，并由设备的正式管理流程启用容器模式。
2. 实际架构与镜像匹配，磁盘、内存和 CPU 有余量。
3. 容器子网无冲突；现有管理访问、防火墙和生产路由有备份。
4. 以管理者批准的网络与文件权限进行部署。不为兼容性临时关闭全网过滤，也不修改系统内核权限或固件。

## 6. 部署顺序与验证

| 阶段 | 操作及验收 |
|---|---|
| 准备 | 保存当前 ROS 配置备份，保持独立管理入口；检查官方容器支持 |
| 发行验真 | 在管理端校验正式镜像与产品清单，确认架构及哈希 |
| 隔离网络 | 建立独立容器网段；核对 VETH/地址/路由，无现有路由或管理口变更 |
| 访问控制 | 仅明确授权来源能连到服务，陌生来源和不允许的目标被拒绝 |
| 导入镜像 | 使用官方容器导入方式，配置专用数据目录、必要的持久化挂载；不额外授予无关设备 |
| 启动 | 先手动启动；检查实际容器状态、版本、认证与核心 READY |
| 连接 | 验证授权连接成功、无效认证失败，外部非授权访问仍被防火墙拒绝 |
| 业务 | TCP 双向正确交付、8 并发连接、半关闭、独立 UDP 回显 |
| 生命周期 | 实测正常停止、重新启动、再次连接；停止后资源可回收且旧网络状态清理 |
| 弱网和模式 | 补足 IPv6、各实际启用 FEC/普通和 Game 档位、上下行；单独记录未经验证项 |
| 切换 | 经批准后再启用开机自启；保持独立回滚入口 |

日志检查可使用 `/log/print where topics~"container"` 和 `/container/print detail`。上次严格测试已验证实际客户端和服务端停止；不能把只看到 READY 当作成功。

## 7. 性能验收与调优

免费 CHR 是功能验证，不是满速性能平台。使用获授权且许可容量足够的 CHR，或实际 ROS 硬件后再做量化对比。

先测正常线路和低/中/高固定业务负载，接着测单流、多流与双向，最后才加弱网与 CPU 限制。每组保持同源、同机、同模式、同负载。

| 记录指标 | 判断目的 |
|---|---|
| ROS 总 CPU 与逐核 CPU、容器 CPU | 确认瓶颈是在路由器还是服务本身 |
| 真实外层字节和 PPS | 单位外层处理成本分母 |
| TCP 有效交付速率及连续交付间断 | 不能用排队或重传量虚增成绩 |
| UDP/Ping 丢失、P95/P99 | 小流业务是否被影响 |
| FEC 原包成组、实际修复提交和接收 | 保护兑现是否真实 |
| RSS、连接数、FD、线程，空闲后回收 | 长期运行是否异常增长 |
| CPU 秒/GiB 外层、CPU 秒/百万物理包 | 衡量系统效率而不单看业务吞吐 |

计算口径：CPU秒/GiB = 观测区间内 CPU 使用秒数 / (实际外层字节数 / 2^30)。分别列出 RouterOS、容器和双端总体成本，不混用业务字节和外层字节。用现有系统资源/Profiler 等只读监控，避免正式压测期间持续高频采样扰动结果。

只有确定实际瓶颈后才调整单一相关参数。不要默认恢复旧 TCP 侧车、强行修改内核、不必要地扩大队列或将实验配置作为生产默认。若物理路由器的 CPU 或受支持网络接口无法满足目标，保留 ROS 执行路由与防火墙，把应用服务放在独立 Linux 设备上是可维护的替代方案。

## 8. 回滚

1. 保持独立管理入口，停止本次新增的容器，禁用其开机自启。
2. 按照部署记录仅撤销本次新增的访问规则、容器网络和独立路由，不清空已有规则或设备配置。
3. 保留凭据与配置的备份。重新启用上一份已验收镜像时核对版本及哈希。
4. 验证正常路由、DNS、LAN 与管理访问均恢复；不得通过删除整套防火墙简化回滚。

本方案不执行任何用户真实设备操作。收到实际设备架构、ROS 版本及可用资源后，才能将上述清单具体化为适配该平台的正式发行工作。

## 官方参考

- [RouterOS Container](https://manual.mikrotik.com/docs/containers/)
- [Container CLI reference](https://manual.mikrotik.com/docs/cli-reference/container/)
- [VETH](https://manual.mikrotik.com/docs/containers/veth/)
- [Securing your Router](https://manual.mikrotik.com/docs/getting-started/securing-your-router/)
- [Configuration Management](https://manual.mikrotik.com/docs/getting-started/configuration-management/)
- [Profiler](https://manual.mikrotik.com/docs/diagnostics-monitoring-and-troubleshooting/profiler/)
- [CHR licensing](https://help.mikrotik.com/docs/spaces/ROS/pages/18350234/Cloud%20Hosted%20Router%20CHR)
- [H3371 隔离环境真实功能验收](https://github.com/lly8666/wbd-next/blob/7c4e295df62f614c3894c85d9a8b5706760ee939/docs/devlog/M0/H3371-ROUTEROS-NATIVE-CAPABILITY-RESULT-20261231.md)
