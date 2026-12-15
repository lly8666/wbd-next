# 开发治理协议 v2

**2026-10-27 效率优先修订**：以真实可用能力为进度，不以提交/Action/日志数量为进度。
下面的批次规则覆盖旧历史记录里“每步intent→S→完整测试→H”的频率解释；权限、真实源码和产品正确性不变。
本轮不增加角色/表单/审批。实施与CI入口见 `docs/architecture/TEST_PLAN.md` 第0节。

## 1. 三种状态不能混为一谈

| 轴 | 权威 | 含义 |
|---|---|---|
| 交接完整性 | 刷新远端后按提交图和请求事实推导 | CLEAN / RECOVERY_REQUIRED / BLOCKED |
| 开发进度 | 工作分支 cursor | planned / in_progress / partial / verifying / ready_for_integration / blocked / paused / superseded |
| 验证资格 | 精确 SOURCE、夹具、配置、run/attempt/产物 | PASS / FAIL / INVALID / CAPACITY_LIMITED / UNSUPPORTED / NOT_RUN / INCONCLUSIVE |

格式检查只能证明结构符合规则，不证明产品正确。事实、判断、计划分开；“实现存在”“某场景通过”“全产品可交付”不是同一结论。

**PLAN021 2026-10-21 用户优先级覆盖旧全量硬门**：精确 SOURCE 的 GitHub Actions **正向功能通过**即足以开放其实际覆盖的已接线模式供下一阶段网络工况验证；无须预先完成真实物理机、全部弱网/性能和全模式宿主机一体化。此为 `FUNCTIONAL_CI_PASS / OPEN_FOR_NETWORK_TEST`，不是全部产品/网络路径自动 PASS。真实 TLS/AEAD、generation、路由/WFP/MTU/DNS owned CAS、独立 Applied/Stop 失败处理保留；未接线/只测组件/仅测试负例保留 `NOT_RUN` 或 `EXPOSED_NOT_WIRED`，允许展示候选但不能用空成功替代实装。详见 `docs/decisions/M0-PLAN021-Actions-functional-pass-opens-network-trial-20261021.md`，历史旧硬门不再阻止测试渠道的公开可选入口。


## 2. 目标、范围与复杂度

当前任务必须能解释：原子动作如何推进模块目标、阶段目标和项目主旨。只把这条关系的简洁结论留痕，不保存私人推理或每轮长篇自述。

每项任务有 task_id、why_now、done_when、一个 next_action。达到 done_when 就停止打磨；没有新证据，不重开历史方案比赛。 **2026-10-30补正：done_when指完整授权任务，next_action只是一阶段；阶段结束自动接后续。旧task完成/空请求/单Action通过不能宣告无任务。当前M0仍以PLAN027第0节五项闭环为准；以后registry正式切换工作包，按该包退出条件，预备028–030文件本身不启动任务。容量止步只限制同族更重工况。**需要新增接口或资源时记录目的、成本、所有者、失败行为、上界与删除条件。

next_action写一项端到端能力，例如“Game2公开入口两条真实lane双向交付并Stop”，
不要写“再加一个ABI/再跑Normal看看”。先画最短依赖链，连续实现调用方、被调用方、配置/GUI、测试和装配清单。
正常路径所需回滚/所有权不删，但新防御性机制须对应已知缺陷、具体回归风险或既有硬门；不为假想多实例/恶意使用扩建框架。
NOT_RUN/UNWIRED是如实披露，不是目标能力已完成；达到当前批次正例即可进入后续网络测试，未授权的全矩阵/物理不挡当前交付。

“原子任务”按可验收能力划分，可包含多项实现和相关反例；不是每包、每断言、每个参数值或每轮聊天各立任务。next_action 表示下一项完整交付，可内含顺序步骤；授权范围内做完这些步骤无需反复等新分配。测试推进唯一细则见 `docs/architecture/TEST_PLAN.md` 第 0 节。不要另建逐断言审批表或治理计数门。

G1 在授权范围内自主执行。G2 接口/职责调整由 M0 合并影响与回归，避免两位作者各改一套语义。G3 才涉及改变用户原则/范围/未授权影响；已有用户授权不能被治理文件重复变成审批要求。

## 3. 一个控制面，多条工作线，一条集成通道

**2026-11-21 M0 分支决策（替代 2026-10-28 的常规直写规则）。** main 是唯一任务登记、接班与集成入口，M0 保持 main 单写者。治理、文档、任务分配与恢复指针可直接提交 main；产品和夹具按一个可验收增量从干净 main 建一条远端 `experiment/m0-<topic>` 短分支。先在 main 的当前计划/cursor 登记唯一分支名、基线或其解析方式及下一动作，再动工；同一增量不叠 PR、不覆盖其他作者。分支与 Draft PR 承载 WIP，不另开工位或复制 cursor。实施期间每个可恢复的小段先提交并推远端，允许标 partial/unverified。无需等待能全量编译才保存，也不用每个 helper 开 CI 实验。昂贵测试先冻结 SOURCE，查已有 intent/run，再按既有契约发起。

**中断恢复。** 以 main.cursor 的登记名定位真实分支、PR 和增量。登记后分支尚未创建则从约定基线创建；已有远端提交而尚无 PR 则在同分支持续并补 PR；有测试 intent 则按 request_id/SOURCE 查在途、已完和 artifact，无法确定不重派。红灯定位首个异常续原分支。已合则核 main 的实际合入内容与精确回执，补漏记 S/H。原增量被否决则留依据并从干净 main 开下一项。未经推送的本地工作不能承诺跨 agent 恢复。新 agent 继承同一 M0；发现并发先核作者/分支头，不 force/reset。

**集成。** 增量达到预定功能/性能范围、相关检查和真实 Stop（涉及生命周期时）后当轮合入；文档增量验治理，实验数据可单独归档。测试前后同时固定基线和候选 SHA，合入前复核 main 与实际 PR head；若基线变化影响语义，重测受影响入口。用非 force 更新，避免合入已否决试验祖先。合入后核实际合成结果与必要集成 CI，再写证据 S 和只改 cursor 的 H；默认启用与平台资格按该增量证据分开判断。其他已有 worker 的授权、分支和 scope 保持原规则。

### 长期提示词与任务发布分离

`docs/prompts/M0.md`至`M4.md`只保存稳定职责、远端发现/恢复、边界和完成纪律，不写本轮task编号、源码、进度、参数或临时优化。用户长期复用同一提示词即可；发布任务不更新提示词。

沿用现有四层，不建新任务系统：**main registry**的`assigned_task`发布唯一当前包，`goal`须给出本轮`docs/decisions/...`的精确路径和该工位章节，`done_when`给简洁验收边界，branch/allowed_paths给权限；**决策文件**保存理由、接口、依赖、冻结来源、测试/停止条件；**worker cursor**记录当前事实及下一动作；**evidence/devlog**保留精确结果/过程。说明文件写“建议”或聊天提到一个优化不等于已发布任务，权限生效只看main registry。

M0一次提交本轮任务说明与registry分配（涉及权限按现有规则修订），不代写worker cursor为已开始/已完成，不把几步内部实现拆成反复派单。worker启动/恢复和关键外部动作前刷新registry：若task变化，先结算旧包未记事实及在途动作，再切到新包；若仍是旧包ready，查询接线反馈或等待，不从旧计划自选下一优化。引用缺失由M0补明确入口，不让worker猜旧文档。包内无需每个提交重新分配，达done_when交付即可。

历史索引和source-lock中的旧资格描述不能覆盖实时cursor及SOURCE证据。热文档只保留当前入口/未解决项，历史结果通过引用保留；不复制整套日志到每份提示词。

main 的 registry 是权限依据；worker 分支不能通过修改自己的 registry 扩权。worker 的 cursor 是当前工作事实，不是 main 上那份旧副本。

M0 登记 active role 的 branch、epoch、revision、写入前缀、语义归属、goal、done_when；工作分支从明确基线创建。不同 active worker 的写入范围不能重叠。共享接口、根依赖、CI、章程、全局目录交 M0 串行集成。

### 完整工作包与阶段集成（2026-10-17）

工作包就是现有`assigned_task`的一项完整可交付能力，不新增层级或状态机。它包含实现、必要功能测试、修复、适用成本验证和交付记录；不能拆成每完成一步就等M0重新派单。旧任务完成不自动扩权，由M0一次登记下一工作包；包内后续步骤均已授权。

- **一次明确边界**：复用registry和任务文档，列目标/停止条件、允许路径及排除文件、精确基线和公共接口、必要验证、暂缺真实接线的范围。先核已完成能力，不按工时或聊天次数划包。
- **工位自行推进**：在自己的分支连续实现、用既有Actions测试、定位修复、记录S/H。局部PASS、commit或H不是请求集成；包未完成时`next_action`写包内可执行工作，不默认写“等M0分配”。整包达到done_when才交付并停止无目标打磨；跨聊天沿固定提示词继续该包。
- **依赖不强迫逐步合并**：尽量使用冻结接口和已合入共享类型。必要接口确实缺失时，M0一次处理最小编译接口/夹具入口；worker继续包内独立内容。组件替身不能另造生产认证/数据链路。不跟踪另一工位浮动HEAD、私改其文件或自行拼组合资格；必须消费其产物时固定来源并由M0预先明确兼容范围。
- **模块负责测试**：已有workflow和权限可满足时，worker自行留intent、dispatch、验产物和修复，不等M0代跑或逐次批准。需改共享workflow时M0一次补入口，不建新CI审批队列。功能批量、性能一Action一场景、配对同job顺序和容量停止规则保留。
- **CI维护权与执行权分开**：共享workflow由M0维护，不等于模块测试只能M0触发。已登记工作包内，worker可自主调用已发布公共入口和维护允许路径内的fixture；入口用参数消费精确SOURCE/构建产物，不能每次改版本就要求M0改CI。入口缺失只需一次补齐，复测无需重新派单。公共能力实际发布前如实记缺口；账号403/限流与仓库路径权限分别诊断，不扩散workflow写权限。当前实施方案见 `docs/decisions/M0-worker-selftest-entry-2026-10-19.md`。
- **M0按事件集中集成**：完成当前安全可停的调优批次，或接下来的真实路径需要已交付模块时，核一批精确来源并做受影响组合验证。不等齐四个工位，也不因局部绿灯就中断调优；首次不稳定接口需要时做一次最小接线，不能把全部集成拖到产品末尾。
- **只升级真实阻塞**：公共wire/ABI/所有权契约需变、活动作者同文件冲突、无法独立解决的依赖、共享硬门/数据正确性缺陷，才需M0提前裁决。记录事实、最小复现、受阻范围和建议，独立工作继续；自己的普通编译/单测失败自行修复，不借阻塞越权。
- **等待集成仍保持有界**：交付精确SOURCE/基线、接口/配置变化、测试与NOT_RUN、未解决问题和接线说明。等待期间不刷同样测试、不不断追随main无关提交、不开展未分配功能。M0集成发现的问题仍属原包修复，无需重新派功能任务；交付/暂停及时H，未测新提交不能继承旧PASS。

用户已允许M0调优与其他模块包并行，覆盖旧024“只允许其他工位收尾/结束后才派下一波”的限制。M0优化目标、各角色权限和产品硬门保留，不因此开放生产capability。M0不得同时修改已交给worker的文件，必要接管先明确单一写入者；无需新增总管或另一套进度数据库。

每个分支只有一位活动写入者。普通全新聊天接续同一已释放角色不增加 epoch；发生撤销或重新分配时由 M0 增加 epoch，必要时换 producer 分支。不要仅凭多久没提交就断言另一聊天死亡。

操作前刷新精确 ref；采用 fast-forward/expected-parent 写入，拒绝 force push。GitHub Connect 多文件提交优先创建一个 tree/commit；若只能逐文件操作，保持 WIP，最终 H 前逐提交核对。推送冲突必须重新核对，不能静默覆盖。

epoch/检查器是工程约束，不是恶意同账号写入者的安全隔离。仓库权限和 required checks 是另一层；分支保护实际是否启用必须单独记事实。

## 4. S → H 与中断恢复

S：代码、文档、请求、结果等实质工作提交。H：单独一次只更新本角色 cursor 的提交。

S→H 是事实恢复边界，不是每个内部步骤的检查站。一个批次一次简短intent，可与第一份代码S同提交；
包内正常修复沿用此intent，实际SOURCE由Actions事件/产物固定，不为每次小修另建intent提交。
代码、测试、装配清单和适用功能卡作为完整改动提交；必要WIP可推送，保持partial。
阶段交付、暂停或恢复结束再做一次H。测试结果在同一日志/证据汇总，不反复抄写到registry/project/cursor。
新的外部影响或超出原intent范围须先补记录；失败仍留痕，不长时间积攒未推送工作。

H.checkpoint_sha 指向已核对的 S，避免试图把一个提交自己的 SHA 写进自己。H 的 diff 只能包含登记的 cursor 文件。

checkpoint_sha 与 last_tested_source 独立：前者表示交接覆盖到哪里，后者表示具体检查跑在哪个提交。后续文档提交不能自动继承为“新 SOURCE 全通过”；同时，文档收据的出现也不应抹掉先前精确源码的真实证据。

恢复步骤：

1. 刷新 main registry 与 worker HEAD；校验 epoch/revision/branch。
2. 验证 checkpoint 是 HEAD 的祖先，逐提交检查路径。净 diff 为空不等于没有遗漏工作。
3. 只读取差异涉及的模块规则、修复经验和收据。
4. 有遗漏时新增 recovered 日志，记恢复者、原提交、实际观察、未知项与验证范围。不得伪造原作者理由。
5. 已结束未登记的 Actions 先读 run/attempt/manifest；只有 intent 时先找实际外部对象。
6. 推恢复 S，然后推 cursor-only H；重新查询远端确认。
7. CLEAN 后才开始新的原子任务。CLEAN 且任务 blocked 是合法组合。

缺失祖先、分叉、错误 epoch、非预期作者或超出有界检查范围时不猜 CLEAN，输出 BLOCKED 和具体修复动作。无推送、无保留环境的内容不能恢复；从上个远端动作重做，并承认这个边界。

本工具自动检查明确的元数据/提交/请求一致性；开发意图、语义正确性、真实因果仍需 agent 阅读与判断。

## 5. Actions 身份与副作用

所有执行验证在 Actions。聊天只依靠 GitHub 也能开工，不需要本地 git、常驻进程或 agent 间消息。

外部动作须有已推送的适用批次intent，不能把此条理解成每个自动push检查必须另写一份intent。
自动CI按event+SOURCE认领；正式手动请求继续使用现有request_id、role_id、task_id、source_sha、harness_sha、config_sha256、scenario、seed、kind。
先查同SOURCE/同范围在途或已完成run再dispatch；网络超时不是“没执行”。同批次诊断与修复不新增任务编号或权限审批。

记录 run_id、run_attempt、workflow、job、实际 checkout SOURCE、配置 hash、产物 hash 与环境。相同 request_id 出现两条 run 时标记重复，不能挑更好的一条；重跑用新的 request_id 并引用 supersedes_request。

性能：一个 Action 一个场景/配置/seed、一个测量 job。2026-10-14 用户要求已覆盖旧顺序AB禁令：旧新性能必须在同 job/VM 顺序AB或BA，声明两份完整SOURCE和构建hash，按 ACTIONS_CONTRACT 校验两leg时间/身份。禁止并发争用、跨job冒充同机、隐含多配置矩阵。预声明同配置损伤波形允许。不同模块独立Actions可并行，功能/unit批量执行不等于性能资格。

run-name 供人路由，manifest 和 GitHub API 才用于核验。正常分支 CI 使用 event + SHA + run_id 的身份；手动请求将 request_id 放入 run-name。禁止只凭“最近绿色”认领结果。

正式测量不因普通 push 自动取消；concurrency 分组包含 workflow/role/request，不能全仓共用取消组。当前 workflow 包含治理、native 组件回归和专项性能；范围以本次实际产物为准。

只读审计无法保证外部副作用 exactly-once。intent + 唯一编号 + 先查后发是可恢复的去重机制，出现竞争或查询不完整时停止重复触发。

## 6. 证据与验收

每份 PASS 附精确范围，不使用无限范围的 `all_passed`。关键证据摘要进 Git；原始大数据放有界 artifact，保留到期信息。secret 与业务正文不上传。

runner CPU/ISA、架构、配额、PSI/steal、注入与内核/队列 drop 是性能条件。容量不够不能冒充协议 FAIL 或 PASS；不同 CPU 不直接比较单次 CPU-s。诊断 ON 与默认 OFF 分开，p99 同时报告 missing/goodput，禁止丢掉慢包改善数字。

产品方案未定时不编造阈值。后续验收先声明工况、理论参考与合理允许带，硬门和经验阈值分开。需要改阈值时另记原因、影响和旧结果，不能同一变更悄悄修改题目与答案。

## 7. 有界记忆

热：root 启动集 + 角色 prompt/cursor，总计最多 8 文件、32KiB；cursor 最多 8KiB、每类引用最多 8。

温：当前差异、未结束 intent、近期失败、有关决策，按需读取。

冷：完整 Git、旧 devlog、历史方案与原始 artifact，按明确问题检索。每角色最多 12 个活跃测试请求；完成请求移到归档索引而非持续增加热 cursor。

阶段完成、约 20–30 项变更或接近预算时整理。旧结果稳定路径保留，摘要以 precise refs 指向原件；不能删除失败、吞掉 OPEN 或把历史 next_action 搬回热状态。

修复经验只记录容易复发的非显然行为，不给每个 helper 创建卡片。工位权限和功能语义归属只在 registry 维护；产品能力、配置入口、分支位置和适用资格统一记入 `docs/features/`，两者不是重复权限系统。

网络测试优化按[诊断与接班手册](testing/NETWORK_TRIAGE.md)使用有界记忆：同一M0可由全新聊天接任，先核真实增量和在途run；修复前必须按问题回读相关现行设计、真实调用链及最近修复，引用留在原devlog。热状态不复制完整矩阵和历史，具体实施仍按当前registry包授权。这是既有恢复/开发步骤，不新增工位、审批或平行进度系统。

## 8. 完成与集成

worker ready_for_integration 前：接口行为、正确性证据、适用配置/CLI/GUI、`docs/features/`卡片、资源成本、未验范围、回退方式齐全。M0 重新核实际 SOURCE，集成后跑必要组合回归；模块通过不等于产品通过。

功能登记闭环（2026-10-28修订）：M0 按§3记录真实研发分支；历史或明确授权的 main 研发沿用 main_development_reason，其他已有工位按原授权使用 experiment/work；integration只作已有隔离集成的历史入口。每次产品代码变化在原devlog写 feature-impact：更新列出的卡片，或解释没有产品功能影响。卡片由同一个稳定ID维护；配置、默认值、平台/模式接线、删除/回退都不能漏记。formal 需要实际 main 集成、明确晋级决定和适用产品证据，不能因合并或单测绿灯自动晋级。完整规则和格式在 `docs/features/README.md`。

Governance push覆盖 main、work/**、experiment/**。三类分支都执行 Feature catalog 检查；旧main/work角色身份、路径、证据门完整保留。实验job仅做功能登记契约，不伪造M0身份、不修改registry授权，不声称产品通过。integration不加入自动push范围。工作包若需新增卡片写路径，由集成者一次授予相应文档范围，不能变成逐功能审批。目录变更先在本分支可见；集成者消费实验登记时可先合文档，不必合产品代码。

没有新改动、反例或必需集成影响时不反复跑同一测试。两次同失败无新信息就做更小定位。工具演练不能冒充真正全新聊天验收；二者分别留状态。

## 9. 当前工具

- `validate`：当前仓库结构、边界、热上下文、请求/证据字段检查。
- `audit --role M0`：只读刷新 GitHub，核 main 权限、精确分支、checkpoint 逐提交差异与待确认请求。
- `receipt --result PASS|FAIL ...`：Actions 输出具体 run 身份和文件清单，不能自行证明该 run 结论。
- 治理工具演练：按 `governance-maintenance.yml` 的明确 unittest 模块清单运行；产品专项测试仍归各自 SOURCE/fixture，不以全目录发现代替治理演练。

GitHub API 不可读、权限不足、结果分页超限都明确报出，不回退到猜测旧缓存。

## 10. 中央 Scope 统一采用 G2 完整分页审计（2026-10-18 修订）

**唯一提交/路径/merge 审查标准为 main 的 `tools/worker_scope_ci.py`：** `G2_BASE` 固定冻结起点、`G2_ACTIVATION_MAX_COMMITS=512`、`G2_ACTIVATION_PAGE_SIZE=80`。在有限512个历史提交内，按完整 SHA 固定 SOURCE 分页，检查每页总数/顺序、末尾 SOURCE、SHA 唯一、每个实际提交的完整路径及重命名旧路径、单/双亲和已经由 M0 精确批准的历史工具同步/merge。缺页、反常父关系、越权修改、不完整路径或 SOURCE 不可达必须失败；**不是取消边界或把历史免审**。超过512需 M0单独设计受审的接续方案，不能自动截短成“前512个通过”。

`tools/scope_audit.py` 在**只检出主线代码**的中央 Actions 中直接调用同一个 `audit_worker_history()`；中央自身只追加 main registry 生效权限快照、worker cursor **结构**验证和开始/结束SOURCE祖先关系检查；同源证据/工件及跨分支 context_refs 仍由普通 Governance/专项资格另验，**不加入第二套 Scope 权限拒绝条件**，**不再另用64提交单页审计或第二套主线路径白名单**。任何一次 worker Governance 的完成只触发**该工位**的精确 SOURCE 中央审计；main 修改检查器时由既有 governance-maintenance Action 跑治理工具回归测试，**不自动对四个工位重复扫描完整512提交历史**，避免耗尽共享GitHub API配额。需要另行完整复审某工位时，走该工位正式Governance事件和相应SOURCE，不能借主线push冒充worker新证明。普通 worker Governance 和中央 receipt 是可互查的两条执行入口、同一条**历史路径判定代码**；两者不代表产品通过。

旧 `.governance/scope-checkpoints.json` 和历史中央64增量审计收据**保留作历史证据**，但不再由当前中央 Scope 决定通过/失败；无需 worker 自行修改，不以旧检查点提前截断已发生的变更，也不借移动检查点忽略越权提交。`.governance/policy.json:max_delta_commits=64` 仍保留在 **`tools/governance.py audit` 交接完整性的一次有界 cursor/HEAD 恢复诊断**（与角色 Scope 安全审计不同），中央 Scope/G2 不读取它。旧失败仍有准确来源，不会被重新标成过去已成功。

每份新中央结果带SOURCE、G2 activation anchor、512与80参数、通过的历史提交数/非worker来源数、当前权限快照、control和完成时主线SHA、当前HEAD匹配标记、run/attempt及产品 NOT_RUN。worker SOURCE 不变而 HEAD 继续前进时可产生 `is_current_head=false`，不能拿旧receipt声称当前HEAD已审。任何权限更改或新epoch仍必须按主线真实权限另行审核，不借当前自动审计扩权。

## 11. 控制信息减重

registry 只保留稳定职责、权限与任务入口；cursor 保留本角色当前任务、停止条件、下一步及证据链接。详细 run/hash 放 evidence 一处维护，不在 project/registry/cursor 多次抄写。现有 S→H 不变；一个原子任务尽量一次汇总日志+证据 S、一次 cursor H，不为重复复述结论制造多个文档提交。

写作归属固定：project.next_decision 只写阶段目标/当前入口；registry.assigned_task 是分配依据，goal/done_when 只说明职责和任务入口；cursor.current_task 写当前工作，why_now 写实际缺口，done_when 写本次停止条件，next_action 写一个动作，partial_summary 只补未完成/未验边界。证据中已存在的 run/完整 SHA/统计数字不要抄到多个 prose 字段，正式 checkpoint_sha/last_tested_source 字段仍保留。建议 cursor 约 2–3KiB，8KiB 仍为既有硬上限，不因建议值新增误报门。证据换源码时更新 evidence_refs，历史不同 SOURCE 放 context_refs，不混成同源 PASS。

M0 集中处理共享接口、依赖和真实路径集成。普通模块内测试新增无需申请精确计数修改；必跑用例与特殊 ignore 清单变更仍须解释。达到 done_when 即收口，不因治理升级顺便扩大功能范围。

每轮集成明确一个真实路径目标；当前优先真实 Go 认证会话到 Rust owner，保留 B01–B04、无 HOL、所有权/generation/MTU 等硬门。整理历史时把已完成、仍 OPEN、被替代结论分清；不删除原始失败。

## 12. 日常检查与工具自测分层

普通 push 的 Governance 每次仍核角色/来源、权限范围、请求身份、仓库结构、证据引用；连续性交接另报。其 receipt scope 为 `governance_identity_and_structure`，drills/model 明确 NOT_RUN，不冒充全工具测试或产品资格。worker 的历史 scope 检查器兼容与中央精确 SOURCE 审计仍按第 10 节处理，不静默绕过失败。

**2026-12-15 用户授权的 Actions 减重修订。** 普通 push 只做功能目录、变更声明及现有结构/身份/Scope 检查；main/work 的结构验证由身份 job 执行一次，实验分支在 Feature catalog job 执行。普通 H、日志、证据推送不执行历史产品测试、全仓 YAML/Python 扫描或 pip 安装。保持同 SOURCE 的证据引用硬门；较旧 SOURCE 的真实证据放 context_refs，不混进 evidence_refs。

`governance-maintenance.yml` 只监听明确的治理/功能目录/Scope/公共交付检查器、其测试及规则入口（实际 paths 为准），不再监听整个 tools/**、tests/**、workflows/**、普通决策/START_HERE/日志/游标。规则变更执行全仓语法、明确的治理工具测试模块、结构与模型计算；手动 governance-selftest 的 drills 使用同一治理模块范围。历史产品语义断言和 R0 冻结账本（`tools/r0_qualification_audit.py`）不是当前治理自测；按专项精确 SOURCE/明确任务调用，历史 R0 及产品功能入口保持，不删除旧证据、不改写旧FAIL。规则变更必须验同源 maintenance，不以轻检查代替。

实验长测/矩阵只在本次明确的 workflow 路径或既有显式调用入口触发；不能用整个 Rust/fixture 目录监听加大量 commit-message 否定条件让无关提交产生空跑。已冻结的历史实验保留源码/原run、手动或 reusable 入口；仍需 tag 的旧入口只监听自己的 workflow 文件，不监听一般产品提交。没有明确新测试意图不修改历史 workflow 来触发它。首次治理调整不重跑产品大矩阵。基础 native-regression 和正式交付相关路径验证保留。基础设施失败（runner/WSL/下载等，尚未运行产品）保留失败原记录，优先原 run failed-jobs-only 重试一次，不重编已成功产物；重试仍失败先定位，不无限刷runner。
