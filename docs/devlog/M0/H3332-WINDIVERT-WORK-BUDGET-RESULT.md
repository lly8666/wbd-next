# H3332 WinDivert Game4 实际工作预算预准入实验

2026-12-29 UTC。用户确认按统一实际物理/数学工作预算预准入方向做一次有新机制依据的实验，首先只验问题最重的 WinDivert Game4 Fixed6。**不选择默认，不迁移其它平台，不追加重复试验。** 基线中央 `5e6942b00230d8b5883b5682692d389c88cd2b36` (H3331 selected)。 
```feature-impact
{"kind":"none","ids":[],"reason":"Archive H3332 single scoped true physical+math work-budget A/B; failed joint quality criteria, no selected runtime, default, wire or driver change."}
```

## 方法、精确来源、机制

此前 H3329 C/3330 D 在 WinDivert G4F6 提升吞吐/满组但丧失真实修复和时延。Linux无债全放同类失败。这次不是另一组档位阈值，而是在真实 owner 从FIFO取大 Original 前，以实际开组/即将close形成的数学行、真实旧待生成/未M4行、既有lane FIFO截至真实deadline可服务的物理副本，预估剩余时间的真正串行工作量。数学、封装暂存、同步SendEx/真实M4分别用已有natural batch边界记录真实耗时和实际工作量，不把WinDivert 16/32 staging席等于5ms的NIC真实能力；不新增线程、业务队列、固定Mbps或改变FEC组/TTL/协议/驱动。真实预测有空间则允许现有自然批次；补已有完整MTU组尾、只有实际进行旧工作的该轮才延后，不能因已过期而永久1-MSS锁死；不足真实估计或无法拟合时保持有界一个组探测。Terminal missing仅校正工作余量，不复用H3315长B/s token。当前due/未来错峰copy分账，不要求全部4 lane 延迟副本在同一个5ms内发送。首次实际M4而非生成是逻辑修复兑现，物理副本使用真实M4独立账本。Stage callback Accepted绝非实际提交。所有真实复制/丢弃、到期、队列skip、capacity evict、停止时future/due/expired/unknown分类。

精确候选 detached `75fd68d931fb60c1861b835742ac89b54be6b8f3`（parent 96e7868，最小修正physical earliest deadline；旧96e只build没有实际业务）。[release build 52487914047](https://github.com/lly8666/wbd-next/actions/runs/52487914047)，6项H3332预测/物理stage-M4/future-FIFO/cost/scope/探测+2共享terminal unit、GUI/ABI99 pass，无probe。两臂同源且共同开启物理typed audit及工作shadow观察，A selector未启用保留H3314/15旧行为、B冷 `WBD_H3332_WIN_GAME_WORK_BUDGET=1` actual Divert Game4 Fixed取代长rate及重复gate；WinXDP/Normal/Off/Linux/Android产品完全不变。实际 [52489152212](https://github.com/lly8666/wbd-next/actions/runs/52489152212) / [原始artifact18130994306](https://github.com/lly8666/wbd-next/actions/runs/52489152212/artifacts/18130994306)，同runner A-base/healthy-B/B/A 四个实际35s双TCP满载UP，真实mixed UDP/语音50/100pps/Ping、direct。Win native exact文件/peer selected H3331 Linux x64 artifact同源资格，全部SHA/EOF/owned Stop, four lanes × three kinds actual physical conservation、真实cost/selector全部正确。A-base正用正式CPU校准0.55×（min .25），actual cap flags5/rate1322、member before/after证明，仅限Windows WBD用户进程，Linux peer不限；实际scope两对零drop，direct全175/175，仍有guest global softnet squeeze和cap整进程长暂停，非物理CPU压测保证。

## 实际结果

| 指标 | 健康 A → B | 同硬限额 A → B |
|---|---:|---:|
| 实际 WBD 核数 | .9616 → .9933 | .5415 → .5205 |
| 业务 TCP Mbps | 29.75 → 42.73 (+43.64%) | 10.43 → 17.78 (+70.46%) |
| 双向真实路径 TCP443 bytes (GB) | 1.488 → 2.024 | .549 → .775 |
| 进程 CPU / 实际路径GiB (s) | 24.27 → 18.43 (−24.05%) | 37.08 → 25.26 (−31.88%) |
| MTU 类满组率 | 48.11 → 78.05% | 2.49 → 52.39% |
| 真实已形成组计划 repair | 186825 → 220904 | 107586 → 114991 |
| 真实 math generated | 180158 → 219109 | 105627 → 103299 |
| 真正 logical first-M4 | 180156 → 219109 | 105627 → 103299 |
| 逻辑兑现率 | 96.430 → 99.187% | 98.179 → 89.832% |
| 逻辑未生成 | 6667 → 1795 | 1959 → 11692 |
| 语音100pps RTT P99 (ms) | 54.33 → 237.71 | 234.88 → 268.09 |
| 语音100pps 50ms deadline miss | 45 → 1598 | 1113 → 1519 |
| 网关 ping P50/P99 (ms) | 3/34 → 41/253 | 4/215 → 37/258 |
| 对端 Middle拒 | 0 → 30 | 0 → 0 |

UDP正向均0丢，direct零丢，但实际往返时延不能拿正向UDP0掩盖。真实 outer CPU基于scope exact路径字节，非MTU估算、非有用业务字节、非加密记录字节。

## 物理副本：首次M4与全部真实lane计划不同

同一逻辑FEC repair一旦数学生成且提交GameTx，四条lane全部符合入场条件，本次无MTU/queue skip。每个物理copy维护完整scheduled / staged / actual positive / 各种abandoned账；四臂每lane各source/repair/other严格守恒，negative/dispatch_drop/stop_future/stop_due/stop_expired/stop_unknown均0，**唯一物理缺额是真正deadline_expired**。注意该物理副本deadline是相应copy due后的实际窗口，不把20/60ms future copy错误当作5ms欠额。 

| 指标 | 健康 A → B | 同硬限额 A → B |
|---|---:|---:|
| source scheduled | 570336 → 696332 | 314204 → 357696 |
| source actual positive native M4 | 567485 → 683432 | 277105 → 319483 |
| source 物理兑现 | 99.500 → 98.147% | 88.193 → 89.317% |
| repair scheduled (已生成行×4) | 720632 → 876436 | 422508 → 413196 |
| repair actual positive native M4 | 717731 → 864854 | 372590 → 371316 |
| repair 物理兑现/scheduled | 99.597 → 98.679% | 88.185 → 89.864% |
| repair 物理兑现/**真实闭组计划行×4** | 96.043 → 97.877% | 86.580 → **80.727%** |
| repair physical expired | 2901 → 11582 | 49918 → 41880 |

最后一个综合口径只有本次真实四条eligible lane全部scheduled且无skip的条件成立才能用，不能普遍拿名义倍数替代实际复制账本：它把数学未生成和已生成后未物理提交两个问题一起计入。硬限额B虽然以scheduled分母的实际copy提升1.68pp，但含未生成的完整保护反而降5.85pp，不能据此前者选默认。逻辑plan/source healthy1.310→1.269、actual logical firstM4/source1.264→1.259；cap plan/source1.370→1.286、actual1.345→1.155。比例变化合法源自真实满/短组形状，不能只看较小规划分母。若低频生成短组本来就配置不同rounded r(k)，不硬等满。

逐lane repair实际正M4/expired（四lane每臂scheduled同前相应总数/4）：

| arm | L1 | L2 | L3 | L4 |
|---|---:|---:|---:|---:|
| 健A (each 180158) | 180158/0 | 179668/490 | 179055/1103 | 178850/1308 |
| 健B (each 219109) | 219109/0 | 216684/2425 | 214587/4522 | 214474/4635 |
| cap A (each 105627) | 105627/0 | 104384/1243 | 92814/12813 | 69765/35862 |
| cap B (each 103299) | 103299/0 | 99726/3573 | 91848/11451 | 76443/26856 |

首lane始终真正100%物理repair；主要缺在已安排错峰后lane的到期，以及硬限额逻辑数学没生成。不能将lane1逻辑首receipt误称所有副本保护完整。实际peer Middle在硬限额两臂均0，不是此次主要欠额根因。

## 真正成本和新机制诊断

同worker四个不重叠自然phase实际寿命wall总秒（不是35s CPU、含系统调用等待或调度暂停）。实际工作总量平均 ns / estimated EWMA_ns。

| Phase | 健A total sec / mean ns / estimate | 健B | capA | capB |
|---|---:|---:|---:|---:|
| source ingress | .357/2507/10399 | .305/1751/9086 | .456/5802/9177 | .428/4784/10454 |
| true math poll | .487/2703/5933 | .516/2355/7389 | .814/7710/9648 | .677/6550/5651 |
| seal/staging | 3.021/2351/6357 | 3.386/2187/9188 | 3.142/4836/9314 | 3.567/5163/9008 |
| sync SendEx + actual M4/outer settlement | 30.782/23951/90270 | 32.117/20744/110902 | 28.930/44529/109104 | 35.046/50733/106590 |

实际确认发送样本数量逐臂1285216/1548286/649695/690799，绝对等于逐lane physical positive source+repair，非抽样估算。四phase over5ms 次数：健A 0/0/0/2，健B0/0/0/5，capA1/3/7/45，capB1/2/8/115；cap实际phase最长194–243ms (A)、157–197ms (B)，健康B最大同步send6.5011ms。Deadline真实5ms不是一个慢时钟参数。

这证明最终未完成数学行不是简单“FEC数学核性能不足”：健康B可观察四phase wall中实际sync send+结算约88.4%，math poll约0.52s，而即时/延迟物理复制耗时很大。时长不可等同独立CPU占比，但实际序列机会差异清晰。健康B H3314 pre math4590→29361、post135132→102584、expired flights927→278，提前修复真实改善；cap pre5598→17395, post143549→57745, expired flights246→1388、expired jobs36→156，硬限额仍普遍未及时生成。

| 候选预算真实观测 | 健A影子 | 健B | capA影子 | capB |
|---|---:|---:|---:|---:|
| turns | 95965 | 43878 | 121594 | 30574 |
| estimated | 95745 | 43696 | 121386 | 30388 |
| full_allow |10892|14754|19207|10561|
| tail_allow |82|101|1262|59|
| deferrals |0|1023|0|377|
| probes |84991|28000|101125|19577|
| used_probes |27641|16006|20119|8354|
| empty_probes |57350|11994|81006|11223|
| no_live_probe |49876|26424|65625|18784|
| intrinsic_unfit |139|135|57|207|
| forecast_reject |84853|28942|102179|19827|
| prefix_limited |83597|28225|89083|16633|
| actual old math peak |44|40|52|38|
| physical horizon reachable peak |96|96|96|96|
| expired physical peak |64|44|96|96|
| current deadline min ns |600|0|8100|2200|
| terminal_cuts/recover |125/163|61/113|56/110|27/21|
| terminal pause windows |2|5|55|85|
| final margin permille |1000|1000|1000|1000|

A为影子决策，绝不误称A受新限制。这次有限prefix在大量真实轮次到上限，且预测没拟合时必须有活性fallback，B仍经常probe而非等待一个已充分可验证的未来服务容量。source_copy_q8/repair_copy_q8四臂512=在实际近5ms可服务窗口内观察到2，不是总四lane只有2个计划，未来物理copy另记。尚不能断言该估计是可通过调一个阈值修复的证据；实际健康B业务大幅增加而同步发送、后lane expired、voice和gateway长尾同时恶化。cap整worker暂停使原有5ms短deadline不可完成，B采样排除暂停但调整不能逆转真实已经过去的时间。先前C/D、Linux简单放行或Android更早数学时机已有详细限制，此次不能向其它平台推广。

## 决策

**不采纳H3332。** 统一预准入减少了旧长rate锁死，吞吐、MTU满组和路径CPU效率的收益真实；健康逻辑及综合物理保护也提升。但健康低延迟未保（voice P99约4.38倍，网关P99约7.44倍），硬CPU cap实际逻辑和完整物理保护均劣化；没有实现用户要求的高成组、高真实保护、高CPU有效工作和低延迟并存。预算器每轮有界/整数/无额外线程的机制不能取代同步载体的实际可服务能力。全部证据足够本轮决定，不扩档位、不替换Linux或Android，不再盲调，保留H3331。后续若用户真的要继续寻找结构性上限，优先考察同步提交/封装工作是否有安全的独立执行或更高真实批处理效率、减少热路径系统调用，同时保留真实M4和每lane独立时限；此不是本轮已授权实施范围，也不建议在没有新架构收益证据时继续调发送额度。

[4臂原始机器收据](../../evidence/M0/H3332-WINDIVERT-WORK-BUDGET-ACTUAL.json) · [完整预算/逐lane紧凑汇总](../../evidence/M0/H3332-WINDIVERT-WORK-BUDGET-SUMMARY.json)。主分支不动。
