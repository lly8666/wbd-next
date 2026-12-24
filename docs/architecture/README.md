# 长期运行路径重构方案 v1

> **教学项目说明**：维护者指定本项目供高中生 AI 课程相关实验使用；不承诺防攻击、防篡改或数据包安全，未经独立安全审计。详见[项目章程的教学定位与保证范围](../../PROJECT_CHARTER.md)。这不改变现有机制、功能正确性要求或历史证据。

这是长期设计入口，不是当前进度快照。实现和资格分别读取 main 的 project、registry 及角色分支 cursor/evidence；不得从早期方案推断“尚未开始”或“已完成产品”。2026-10-14 用户明确的同机顺序 A/B 要求覆盖旧版“每 run 禁止 multi-leg”约定。

MTU唯一规范：[MTU_CONTRACT](MTU_CONTRACT.md)，实施为[PLAN027A](../decisions/M0-PLAN027A-MTU-UNIFICATION-20261102.md)，安排在027与028之间；覆盖旧文档的MTU公式/字段含义与超限策略，不改变其他算法的任务归属。规范已定不代表产品已通过。

## Windows方案B（2026-10-28最新授权）
当前Windows产品目标详见 [PLAN026](../decisions/M0-PLAN026-WINDOWS-RUST-NATIVE-IO-OWNER-20261028.md) / [Windows NativeOwner v2](WINDOWS_NATIVE_OWNER_V2.md)：Go保留认证建链与设备/系统管理，Rust 独占Wintun/Npcap业务、M2/FEC/Game/Health；固定双worker、支持动态lane。下文早期v1如写“Windows Go稳态包pump/全部策略永远留Go”只是历史阶段计划，不再是当前授权。现有Linux原Rust路径不动，新增产品功能/性能须真实验证。

## 结论

采用 **原 Go 控制层 + 同进程 Rust 数据引擎**。建连、借站 TLS、认证、地址分配、配置/GUI、系统安装和网络管理沿用原方案；长期逐包执行的编解码、FEC、独立 AEAD、外层恢复、队列/定时器、TUN/raw 收发迁入 Rust。先减少重复工作和调度成本，再谈换语言的收益。不会重新实现完整 TLS、完整 TCP 栈或另一套管理平台。

Normal 是一条 lane 的同一引擎。Game 在一个逻辑方向只做一次 LINK/FEC，多个 lane 各自加密和发包；收到任意 lane 的有效 shard 都进入共同恢复状态。各 lane 的序号、密钥、nonce、TCP 外观保持独立。固定 off 走短路径，不创建 FEC 编码状态。自动档继续由Go唯一冷控制点决定，2026-10-18用户授权按[FEC v2](FEC_V2_BALANCED.md)重设选档规则，不并存两套控制器；历史未关闭项保留。

2026-10-23最新方案为[机会式外层重传与MTU v3](../decisions/NETWORK-OPPORTUNISTIC-REPAIR-MTU-20261023.md)：外层不承担低损修复SLA，最多一次，持续DATA不靠PTO猜测；按实际缺口、有限候选与额度维持TCP-like。首发/低CPU/无跨业务HOL优先。30%充分负载修复下限、无损近零重传、TCP500应用目标、统一MTU和同机CPU验收均按该决策，旧恢复参数仅解释历史。产品实施进度读证据，不把本方案标作已实现。

## 只按当前任务读取

实施入口是 **[模块施工说明 v2](modules/README.md)**：逐模块的结构、接口、执行顺序和反例门已经细化。该目录对receipt、桥接、KDF/admission、内存与解码的明确修订优先于v1总览；不必一次读完所有模块。

M0当前任务从 main registry.goal / M0 cursor 读取，主线整改见 [完工包](../decisions/M0-MAIN-CLOSEOUT-20261028.md)。早期热路径成本方案仅作设计历史，不能从它重新派模块任务；FEC历史工位已完成。修哪个模块再读哪份设计，不把旧阶段OPEN直接变成今天待办。

| 文档 | 解决的问题 |
|---|---|
| [FEC_V2_BALANCED.md](FEC_V2_BALANCED.md) / [专项测试](FEC_V2_TEST_PLAN.md) | 2026-10-18新授权：无旧Go数据互通要求，短块/新头/固定与自动档/跨平台；覆盖旧FEC格式和参数约束。工位开工见[工作包与提示词](../decisions/M0-fec-v2-workpacks-2026-10-18.md) |
| [HOT_PATH.md](HOT_PATH.md) | 模块、所有权、线程、跨语言边界、Normal/Game、FEC/加密选择 |
| [RECOVERY.md](RECOVERY.md) | 快速恢复、反馈、放弃、稀疏例外、时间/缓存计算 |
| [COST_MODEL.md](COST_MODEL.md) | 数学模型、具体数值、CPU/延迟指标、哪些不是承诺 |
| [MIGRATION.md](MIGRATION.md) | 旧模块复用、分阶段任务、并行界面、遗留问题 |
| [TEST_PLAN.md](TEST_PLAN.md) | 编译复用、同 job A/B、覆盖矩阵、容量停止规则 |
| [SOURCES_AND_DECISIONS.md](SOURCES_AND_DECISIONS.md) | 原始聊天与源码依据、开源选型、否决理由 |

入口文档不是每天追加的日志。当前进度只在角色 cursor；事实日志与证据仍使用既有 devlog/evidence。模型输出进入 Actions artifact；不把理论输出称为产品测试通过。

## 开工边界

任务分配与角色是否 active 以 main registry 为准，进度以登记分支 cursor 为准；已有共享类型、构建入口和组件证据不重复初始化。固定提示词不自行授予写入权限。接口冻结表示明确一次当前版本，不表示永远不能用证据改进。原版未收尾的 Windows 工作继续原仓库，按迁移表后来移入。

本方案的数值分为：用户硬要求、可核验公式、初始工程参数、测量后再定的目标。Agent 发现不合理指标，应提交计算/证据和替代允许带；不得偷偷改硬门，也不要为了守住错误数字反复做负向优化。
