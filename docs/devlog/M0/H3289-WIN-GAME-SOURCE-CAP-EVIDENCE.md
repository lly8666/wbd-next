# H3289 Windows Game Fixed 源容量修复独立实证

## 结论
- Windows Game2 Fixed6 同一 runner 真实两臂业务均通过。把实际 FEC 投递前源缓冲余量纳入新源预算后，50/100pps 语音实际送达/回声丢包从 9.00% 降为 0；高 PPS 同尺寸 UDP 和大 UDP 丢失均大幅下降。新增候选源拒绝各分类均 0，确有大量原容量压力，未扩大队列、未重试已尝试的 FEC 源。
- 候选 TCP 35.02→30.26Mbps（−13.61%），成功样本语音 P99 约64→207ms；含缺失的100ms deadline miss 9.00→27.59%，150ms 9.00→11.25%。候选 WSL 路径独立控制包 P99 7.22→19.42ms，存在真实抖动，不能解释全部语音尾延迟。候选解决丢包而非完成低延迟 QoS；不应将两者混同。
- Game4 Fixed6 候选真实单臂 0 forward voice loss、4TCP exact；未形成该模式同机对照，不作因果吞吐/延迟收益宣称。
- 两模式使用真实源/内层 FEC/原始 WinXDP 与 Linux L4、未经 probe 的正式 DLL、实际 owned Stop。Action 因已知 mixed-source 后置验证错误为红；保留原证据，不为绿屏重复真实业务。

## 产品与构建
基线 Win / Linux peer 皆为 `3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1`。候选 `4ab9f4b86efd85d7e97e73bee52caf8fea141868`（H3289 base `5c442db82eec378586dc5984f1a8d97c2531e489`）。Win-only new-source amendment `c9bb05071e31398443ac14b1b189c970358c7adf`，后续仅恢复原 mailbox cfg。前两次真实构建失败 51976532915、51977143108：H3288 在插入 BulkPressureSnapshot 时吸收原 Linux/Android mailbox cfg，首次 test 编译失败，v2 test 2/2 通过但 release 同错。最终恢复 struct 和 mailbox 同一原平台 cfg，Windows 真 release pass。

最终原生 [build 51977826848](https://github.com/lly8666/wbd-next/actions/runs/51977826848)，job160707156106，两个针对性 no-probe 单测 2/2，正式 Win release Go/Rust、95/95 direct GetProcAddress ABI、GUI468 PASS；artifact17923746743，`WBD-Windows-x64-H3289GameCap.zip` 13,555,469B，SHA256 `f9b86ece82912c728b61fc22a46d64a3def92a2ea2e3f14e9df56c0bcd9f40f2`。不是发布给用户的选定包。

### 源码精准 blob
| path | blob |
|---|---|
| crates/wbd-engine/src/memory/mod.rs | 88971d00d95d8a26cc0ae111575dcf42894aa537 |
| crates/wbd-engine/src/runtime/game_shared.rs | 0b6cfb368e4a090a0f52963d93b077e6e9ba71b5 |
| crates/wbd-engine/src/runtime/game_shared_tests.rs | 8ab7c102d41397a02cfe5a435d2a781f02da7af5 |
| crates/wbd-engine/src/v4_game_fec.rs | 5788891dffc928fffdaad628cb518cb25efe5db7 |
| crates/wbd-engine/src/v4_game_lane.rs | ce7839e962ddc3ce620c4deafee1dc317f21e4a7 |
| crates/wbd-engine/src/v4_windows_game_native_runtime.rs | e4097f6146b2df2853c06913327d3a33c00f5d1c |
| crates/wbd-engine/src/v4_windows_game_owner.rs | 5ea046ccfea94a1d2d9db72927f3cf9cf1abaf41 |
| crates/wbd-engine/src/v4_ingress_fair.rs（仅恢复原 mailbox cfg，可独立选） | 306895112b4d59d27db502580889ca4477db507f |

原始 source_cap 仅 graded repair penalty，正 credit 永远至少1，不看实际 128-slot encoder source arena。native_game_offer_batch 对已读帧逐条 try-offer、拒绝后 generic rejected；Fec2Owner callback false 仍可能保留原源供 parity，不能重试产生新 logical ID。候选按实际 encoder seat（必要时原 bounded return drain）限制前读，Game2 同时保证 non-staggered GameTx jobs/bytes/qualified lane 与原 arena，Game4 保留 4096 stagger eviction/receipt 合同。0 credit 继续原 Health/repair due/receive/driver event，在 park 前重新查询真实返还，仍0不监听不可消费 Wintun event。未改变 FEC 补偿/PN/crypto/repair horizon，未引入固定限速或新队列。新失败分类只在失败或容量约束时计数，Stop 输出；不新增每包诊断格式化。

## 测试身份与限制
[Action 51978570029](https://github.com/lly8666/wbd-next/actions/runs/51978570029)，fixture `2bec61d2123ae0484b52003fb3ec196da60f4cb1`。冻结同一 original Linux 3f55 peer (run51956423565)；Windows baseline exact3f55 (run51958589726) vs candidate4ab9。Native no-probe manifests、95 ABI、实际相同签名驱动 hash 均过。75s pressure + 15s idle + 10s recovery；4 unlimited TCP、12kpps 128B small UDP、2kpps 1152B bulk UDP、50/100pps 实际128B UDP echo、同 outer IPv6 route 独立5pps echo。两个端点分别绑定一核，Win/WSL物理隔离不能保证；不使用跨 OS one-way clock。

Game2 job160709520743 baseline→candidate；artifact17923759722 SHA256 `620661eba461b5566653c694f085bd20aa74d8bd2d1c81f9afa7741eb8a3aa99`。Game4 job160709520400 candidate→baseline，artifact17922974349 SHA256 `5578ba65004f0f36f4585e2c6ebb9c212abe8fd95716978d8fe603d4fd8b0ee7`；均本地逐字校验和 ZIP integrity passed。Game2两真实产品子进程 rc0 且 `WL_PUBLIC_REAL_MODE_RESULT game2-fec PASS`；外层 arm rc baseline0/candidate1。Game4 candidate rc0 `WL_PUBLIC_REAL_MODE_RESULT game4-fec PASS`，外层 rc1 后未运行 baseline。已知实际错误边界：`tools/m0_outer_windows.py:verify` L174 默认强制 report.product_binary_source==report.linux_binary_source==source，合法 mixed candidate 的已验证 manifest 为4ab9与3f55，必不等；在真实业务 Stop 后执行。原筛选日志留有 Traceback 及产品 PASS，但没有内层 AssertionError 完整 traceback；未生成 candidate outer-qos.json。所有已形成真实业务保留，不能宣称整个 Action green。先前 51976784646 两job在无候选包的 exact wait 失败，未运行业务；v2 fixture 没派。

## Game2 Fixed6同 runner（baseline→candidate）
| 已实测指标 | baseline | candidate |
|---|---:|---:|
| 4TCP exact hash/EOF | PASS | PASS |
| TCP Mbps | 35.023 | 30.256 |
| 50pps source accepted/forward/echo | 3750/3408/3408 | 3728/3728/3728 |
| 100pps source accepted/forward/echo | 7493/6823/6823 | 7425/7425/7425 |
| forward/echo pressure loss | 1012/11243 (9.00%) | 0/11153 |
| recovery forward/echo loss | 5/1500 | 0/1500 |
| 50pps RTT P50/P99 ms（成功样本） | 26.103/64.618 | 38.462/207.331 |
| 100pps RTT P50/P99 ms | 25.936/63.986 | 38.310/207.324 |
| 50/100/150ms deadline miss（含丢包） | 1373/1012/1012 | 4105/3077/1255 |
| receiver max gap 50/100pps ms | 96.586/58.761 | 285.026/442.489 |
| direct accepted/echo | 375/375 | 375/375 |
| direct P99/max ms | 7.216/11.434 | 19.416/203.497 |
| same-sized highpps UDP accepted/lost | 887616/81944 | 870972/384 |
| bulk UDP accepted/lost | 148648/15805 | 146232/28 |
| origin socket drops | 0 | 0 |
| UDP sustained70% pressure gate | both true | both false |
| Win process pressure % core | 45.46 | 44.17 |
| Linux process pressure % core | 98.54 | 98.24 |
| Win pinned core pressure % | 93.72 | 93.65 |
| Linux pinned core pressure % | 99.29 | 98.91 |
| Win CPU seconds/GiB | 66.89 | 67.68 |
| Linux CPU seconds/GiB | 142.92 | 148.07 |
| Source pressure scans/drop/deferrals | 17829/402/17427 | 14458/71/14387 |
| Source capacity turns/zero | not instrumented | 48315/37880 |
| Source arena/owner/submit refusals | not instrumented | 0/0/0 |
| FEC failed source_not_ready | not instrumented | 0 |
| FEC source accepted/repair copied | 1244180/1520716 | 1291732/1577575 |
| Win XDP published=completed | 5537795 | 5753572 |
| Linux wan0 RX delta | 5537501 | 5753249 |
| Linux Game raw | 5529782 | 5696058 |
| Linux RX authenticated_some | 2764878 | 2861048 |
| invalid/stale | 0/0 | 3895/5128 |
| Linux TUN actual product delivered | 952594 | 1031816 |
| TUN netdev RX delta | 952552 | 1031774 |
| raw softnet drop/squeeze | 0/223 | 0/322 |
| outer qdisc drops | 0 | 0 |
| Linux L4 pub=complete pending0 | 661726 | 489738 |

Offered totals within7% (small −1.88%, bulk −1.63%) but candidate局部生成压力不足（非完全匹配的稳态负载）。两真实 source cap 拒绝均0是候选计数，baseline原无failure reason counter，不能把baseline每个丢包都归源arena。基线 logical symbols source+repair=2764896，server auth_some=2764878，差18；大量未交付内层包不可能来自成功发布后线路损失。候选Linux raw缺口略扩大、真实FEC invalid/stale非零，说明仍需独立RX/调度工作。零源预算不得恢复成丢弃源换尾延迟。CPU匹配、实际持续高载，未见新增显著CPU空转，但无专属park/wake counter，不宣称完全无busy spin。

## Game4 Fixed6候选真实单臂（无同机 baseline）
- TCP 72.732Mbps，4/4 hash/EOF真；voice50/100接受3750/7496、forward均0缺；echo缺102/227（2.925%），P99 289.857/288.163ms；direct375/375 P99 14.225ms。
- 128B highpps UDP621/890496缺、1152B bulk59/149224缺，无 origin socket drop。原Win source pressure scans47290/drop680/deferrals46610/qualified112/deferred0，应用bulk缺680恰合但非逐包归因。
- source capacity_turns275229/zero233825（仅受限turn的84.96%，非全worker）；invalid/offer_capacity/offer_invalid/offer_other/arena/owner/submit/source_not_ready全0。Source accepted1664144、parity offered1793254/copied1793170、expired22813。
- Win XDP publish=complete10,239,043/pokes1,436,475，credit_limited0/invalid0；Linux wan0 RX10,238,106、raw10,219,123、auth_some3455437、invalid3656/stale0、TUN实际1,054,118、netdev1,054,073；softnet drop0/squeeze4559，qdisc drops0。Linux L4 pub=complete1,813,700 pending0。AF_PACKET PACKET_STATISTICS未采集，不能声称socket drop0。
- Windows process压力79.79%核，pinned core98.86%；Linux process压力98.38%、pinned99.06%，两个endpoint仍真单核近饱和，非低载伪改善。CPU/GiB Win70.94 Linux87.18；Win/WSL物理隔离未知。
- 原 stagger mode2 scheduled [3457398,...]、sent [3457261,3366625,3309378,85843]、capacity_evicted第四副本3367221；此为原 deliberate duplicate capacity boundary，不等于首副本业务丢失。不能与不同run的原10.77%或19.37Mbps作因果比较。

## 选择建议
共性前读真实容量修复从实现上避免了无知情丢失且保持真实原FEC合同，可作为独立正确性修补评估；但在单核压力下未完成实时QoS目标，尤其 Game2成功样本尾延迟和真实100ms deadline明显恶化，需结合独立 Linux RX batching/D 结果决策。不要为了绿屏重跑已有效Game2两臂；Game4仅单臂，若需主张其性能变化才进行一组真实同机比较。后续Win稀疏队列保护须建立真实低率tuple资格并利用现有源容量、保持同flow FIFO/实际FEC/ACK/health，不使用固定带宽限速或随意读取丢弃。
