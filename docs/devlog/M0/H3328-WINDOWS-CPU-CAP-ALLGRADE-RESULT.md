# H3328 Windows 上行全模式本端 CPU 限额审计

日期：2026-12-29 UTC。**纯审计，不选择新算法。** 当前产品源 `ce1732d5d1e86497e041535afc776fc07f7dcaa9`（H3319本端Linux FEC调度；Windows H3303/4 与 H3317 既有默认）。用户要求限制 Windows 客户端 CPU，验证 WinXDP/WinDivert 所有模式与固定档位，判断是否应该像 Linux 一样将本端机制简化为 FEC / Off 两类。主分支与产品源码/开关不动。

```feature-impact
{"kind":"none","ids":[],"reason":"Archive H3328 exact existing Windows all-grade same-host actual CPU-capped uplink audit; no production runtime, policy, defaults, or protocol changes."}
```

## 实际工况及证据资格

- WinXDP、WinDivert 各25 cell = Normal Off + Fixed0–6 + Auto（9），Game2 Off + Fixed0–6（8），Game4 Off + Fixed0–6（8）。Fixed0 仍为有FEC（16+2），另有真正 Off；Auto按实测内部profile统计。单向上行，35s正式业务，2条不限速长TCP，低流量大小UDP、语音50/100pps、网关ICMP、独立物理路径direct echo，无netem/带宽shaper。
- 同 Windows-2025 runner 同种模式/后端的 A 不限制用户进程 / B 真正内核 CPU hard cap。A 正式实际CPU校准 B 目标×0.55、最低.25核，Windows Job Object ENABLE|HARD_CAP，加入真实 wbd client PID，覆盖Go/Rust线程，不加CPU affinity、不限制整个Windows、驱动DPC或WSL。Linux同源生产服务端，不限CPU。不声明是实际手机/AX200或物理弱CPU测量。
- 精确生产包构建 [Windows 52461988651](https://github.com/lly8666/wbd-next/actions/runs/52461988651)、[Linux x64 peer 52461988657](https://github.com/lly8666/wbd-next/actions/runs/52461988657)。夹具仅 scratch，pilot6 [52463038781](https://github.com/lly8666/wbd-next/actions/runs/52463038781)；其余44 [52463824834](https://github.com/lly8666/wbd-next/actions/runs/52463824834)。50/50配对、100正式业务臂全部真实SHA/EOF、owned Stop，均Action success；先6格用于验证夹具并计入50，无重复跑。
- 50/50 B 的 Job begin/end flags=5、真实进程成员/精确rate保持一致，A 无实验Job，所有100臂 Linux cgroup `cpu.max=max 100000`。全部 cap 实际CPU / 目标96.60–104.39%；B/A实际核数53.13–62.68%。正式窗Win34.781–35.016s/Linux34.611–35.081s。客户进程实受限，不仅仅读取配置。cap端 Linux 全部核心峰<95%。
- 100/100 fixture veth关闭GRO/GSO/TSO，l4router0 双向精确IPv6 TCP443 src/dst filter 只gact pass，无shaping，实际 bytes/packets，排除独立direct echo，作为同一计数位置的路径实际WAN处理分母（非设备驱动发包字节，非 MTU×包数；TC内核skb层口径，不等同有用业务）。旧41803 pass-only精确selector经raw artifact复核，不把计数器当限速。CPU成本用正式实际进程CPU秒除以真实路径双向GiB，不将不同runner吞吐相互横比。
- 7对有scoped真实drop：WinXDP Normal Fixed2/3/4/5/6、Game4 Fixed2/5，其他43对scope无实际drop；global softnet time_squeeze 非零，存在39对A host/guest pressure，因而**没有全链路完全无干扰的严格同机因果样本**（本端真实FEC自身账本及cap证明仍有效）。direct echo p99配对差均<20ms，只有XDP Game4 F5 direct丢包。不能把scope重复计数的同一drop累加，更不能把time_squeeze当数据包丢失。
- FEC兑现=已关闭组实际planned行数分母，数学生成/offer/真实M4 positive logical copy分别统计；Game真实每行首次credit非lane物理副本。M4不保证对端独立接收。Game MTU满组率为MTU类真实k=16组数/关闭组数，独立于修复兑现。Normal旧账本没有独立offer，NA。Off无FEC分母，NA不是0。Game4和Game Off默认未开C3，独立逻辑重传账本缺失则NA，不为观测改产品默认或增加每包统计开销。

## 全档加权FEC真实兑现

每组按真实planned加权，非七档%算术平均。A/B同个cell配置不变，只有WBD进程CPU硬限；不同cell计划量/runner不同。

| 模式 | WinXDP A → B | WinDivert A → B |
|---|---:|---:|
| Normal Fixed0–6 + Auto | 100.000 → 99.866% | 99.991 → 99.590% |
| Game2 Fixed0–6 | 99.323 → 96.648% | 99.591 → 98.780% |
| Game4 Fixed0–6 | 98.702 → 94.474% | 99.030 → 98.430% |

| B 实际缺额归因 | 未生成 | 已生成但未真实copy |
|---|---:|---:|
| WinXDP Game2 | 56,880 | 0 |
| WinXDP Game4 | 89,152 | 1,817 |
| WinDivert Game2 | 8,441 | 0 |
| WinDivert Game4 | 7,727 | 59 |
| WinDivert Normal | 6,722 | 810 |

WinXDP Normal B 每格99.786–99.934%、Auto99.843%；WinDivert Normal每格99.123–99.806%。全部Normal C3/C4未激活新数据限速，Divert Normal cap Middle拒收0，逻辑重传0.000573–0.002270%，单位实际路径外层CPU中位+7.12%。所以无证据支持正常Normal多叠一层FEC限速。Off没有FEC，真实队列/信用路径单独判断。

## 真实重点样本

- WinXDP Game2 F6：TCP 113.87→54.28M，WBD .816→.440核，copy 98.832→95.476%，全部缺行在生成前。MTU满91.68→97.53%，但组年龄最大9.76→271.86ms，expired_jobs34→172。peer Middle拒收25822→10385；无scope实际drop，direct p99 17.5→11.0ms。C3 triggers1→3，逻辑重传6.466→4.997%。C3已有反应但不能补足本端FEC数学机会。
- WinXDP Game2 F0/F1/F2 B：copy99.167/99.783/98.016%，MTU full95.20/97.54/96.67%，逻辑重传16.09/18.00/17.37%，peer Middle拒收约8.37/7.70/7.35万，scope无实际drop、direct p99约10–16ms。C3确实enabled但high_windows=0,triggers=0；阈值要独立本端压力，接收端消纳不足不是本端FEC全部兑现能解决的。Game2 Off的cap peer Middle拒收379161，Game4 Off127303，Normal Off6388；不能把Off无独立重传账本说成重传0。
- WinXDP Game4 F6：copy96.625→87.217%，MTU full84.70→90.10%，MTU age_max12.33→300.89ms，expired_jobs40→332，peer Middle31962→18673。WBD .766→.428核，scope两臂实际drop=0，B guest core peak75.3%、direct p99 27.6ms。F4 98.626→93.202%，F3 99.669→97.907%；G4 F5也下降但scope drop混杂。WinXDP高档Game本端真实修复显著不足，即使组更满；并非主要缺在生成后驱动提交。
- WinDivert Game2 F6：TCP56.53→23.21M，copy98.974→97.555%；MTU full95.66→79.34%，H3314 peak_queued_rows47→80、expired_jobs9→37、flight_expired428→492；H3315 resolved281726→147172/missing2890→3599，activates1→1,reductions0→2，C3 0→0，peer Middle255→11，UDP零丢，scope无实际drop。全7档B加权98.780%，H3315仅F6激活，实际缺8,441全在生成前。不能仅凭较高copy宣称吞吐和效率都健康。
- WinDivert Game4 F4：A .99553/B .56161核，目标.5476；实际 TCP53.08→16.29M，实际双向path bytes1,950,156,343→602,030,184，单位CPU 19.19→35.06 s/GiB（+82.66%），MTU满89.73→23.52%，copy97.49→98.05%。H3315 activates A/B1/1,reduces3→5,min cap6.342→1.955 MB/s, MTU age13→259ms, H3314 queued rows36→48,expired42→86。scope及global softnet真实drop均0，direct175/175，p99 14.12→13.08ms，guest峰78.7→52.9%。A host有6个≥95%采样，因此为实测观察而非完全隔离的控制器因果。Divert G4全7档B96.219–99.553%，MTU full13.07–97.31%、age258.6–455.7ms，H3315 F3/F4/F6激活1/1/5。单位外层路径CPU中位+9.86%。

- **WinDivert Game4 F6单样本异常，不能按高兑现率认为健康。** A不限CPU、实际仅.4067核、whole host未饱和、Linux .428核、peer Middle0、scope/global实际drop0、direct175/175 P99 12.45ms；35s TCP应用吞吐却仅1.373M，MTU满组4/10994=0.0364%，copy仍99.629%。H3315 activate1/active64windows，cap_min88733 B/s，max1.36345 MB/s、increases56、release1。B实际.25491核（目标.25）、TCP反升3.539M、MTU满13.071%、copy96.219%、age455.69ms、H3315 activate5/reduce4/missing2459，direct175/175、3.22ms、Middle0；网关ping35/35 P99 16ms变33/35 P99 401ms。此为真实极低业务/满组分母、长期rate gate的异常证据，不是B性能优化证明，不追加重复试验。

## 归并结论及下一步边界

1. **两套真正本端机制合理：Off仅保留真实驱动信用、容量和原有队列；FEC统一真实修复工作协调。** Windows Normal已复用 `FixedStream::pipeline_source_cap_for_slots` 的实际profile ratio和既有fair penalty，H3319额外的open_source/ready-row bonus仅Linux。现有Normal运行证据良好，不应为了统一代码而改变正常路径行为。可以复用纯共享函数保持行为一致。
2. 最有必要统一的是WinXDP Game2/4与WinDivert Game现有修复工作调度：`runtime/fec2_owner.rs`已有O(1) queued_rows，`v4_game_fec.rs`及H3314已有真实queued/active/uncredited/plan等；共享本轮 RepairWorkPlan，真实ready rows/期限/真实发送席位，使用XDP descriptor与Divert同步stage各自适配。WinXDP Game现有每外层turn修复数学机会通常1个quantum，Divert可在之前/之后多个真实欠债服务机会；优先修复已到期前可生成的行，并用现有发送预算借用少量源包机会，而非全局固定速率、逐档调阈值或扩大ring。真实M4才算偿还；过期另计。避免引入新的线程/队列/常驻轮询、重复rate gate。Normal只有实际少信用时源包挤占修复且实测证明才调整。
3. **不要原封不动复制H3314+H3315整个控制器到所有模式。** 现有Divert已显著提高修复兑现，但G4若组满率/成本大幅下降，说明仅看copy比率不够。先统一工作协调的最小核心，再用同机固定硬限、正常线路无硬限/弱网验证，不改变游戏repair TTL来制造统计好看，不承诺在全进程停顿数百毫秒时还能满足5/10ms数学时限。人工Job cap调度暂停与自然低速CPU不是同一物理实验。
4. C3/C4不是额外的两套FEC调度器；同一 AdaptiveRelay 在不同实际修复强度选择历史质量策略。健康Normal和低档Game样本无触发不等于无价值，C4既往180s真实重传降低幅度大；C4还可能因无本地驱动压力的高残余重传（远端情况）而触发。只在独立高RTT/GE对照证明无需其质量调节仍保持重传/拒收/UDP/短流、CPU/吞吐才考虑删除；本轮不把跨端H3320–27实验当默认，不新增其它被测变量。
5. 本轮**只做全档审计和工程决策**；没有修改产品源码、默认或驱动，没有额外重复动作。当前证据支持Game最小统一工作调度候选，不支持所有模式改成一种固定限速器，也不支持整体删除既有质量控制器。

[全50格紧凑指标](../../evidence/M0/H3328-WIN-CPU-CAP-ALLGRADE-SUMMARY.json) · [100臂机器明细与原始回执](../../evidence/M0/H3328-WIN-CPU-CAP-ALLGRADE-ACTUAL.json) · 原始 Actions artifact保留所有业务、WBD、Job、TC、WSL、CPU和质量日志。
