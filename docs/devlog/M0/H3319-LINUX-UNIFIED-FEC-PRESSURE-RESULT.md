# H3319 Linux 真实 FEC 行债协调与接收压力实验

日期：2026-12-29 UTC。产品基线：`3a2667cb14f67360b4623cc2daca98aa9d660314`（H3318审计；H3317 runtime）。选定本端源码 `3b0c74563a3ad06fbd7be001f800accd2d1572d4`。仅在 `experiment/m0-win-android-integration-h3085` 收口，不合 main。

```feature-impact
{"kind":"updated","ids":["fec-fixed","fec-auto","game-fixed-fec"],"reason":"Select common native Linux sender actual FEC row scheduling for Normal Fixed/Auto and Game Fixed all grades, client/server; keep existing wire/TTL and exclude peer-feedback experiment. Record actual CPU/repair/throughput tradeoffs, exact selected dual-arch release build and unchanged Win/Android defaults."}
```

## 结论

- **Linux 本端 Normal Fixed0..6 / Auto、Game2/4 Fixed0..6 默认启用统一的实际修复行债调度**（原生 Linux 客户端/服务端、上下行共用）。Normal 用现有真实 M4 批席位按源/修复比例预留及实际ready rows借席；Game 在现有真实TCP生成8席及4×4修复量子上，按实际ready债及已终结未兑现债作有界工作量调节。没有固定 Mbps、增加 TTL、线程、队列或改变FEC数学/协议；Windows、Android、Game Off、Normal Off 不改变默认策略。
- **Game 对端压力反馈没有采纳，产品中不包含它。** 认证反馈确实可降内部重传，但 ARM 下行两代候选均约25–30%有用吞吐损失、接收成本升高；不逐档/架构套不同参数掩盖此结果。后续若要解决，该方向应从真实首次生成调度和客户端 Local ACK/批处理效率着手，而非继续调40/200ms限额。
- Game本端明显改善了极端CPU受限时的真实修复兑现，但不是全程100%保证，也没有保证极端CFS暂停时全部MTU组满；在35%CPU额度一组中消除绝大多数欠额，代价是有用TCP降低18%。外层单位CPU近持平是主要取舍依据，有用业务CPU的代价单独记录。

## 真实机制

### Normal

原先有open FEC源但尚无closed/flight时，短暂的空转判据可让源占满31个M4席位，组随后关闭时已无足够修复席。现有FEC owner以O(1)真实队列行数维护，在已有open source时提前按当前profile的原生比率限制新源；现有ready closed/live row超出预留时仅从同一个批次额外借最多4席（与已有graded penalty取较大值而非叠加）。无过期行补发、无伪造M4确认；控制和既有合法分组/定时不变。该算法不写每个档位的独立参数。

### Game

旧aggregate cap通常16，而真实generated TCP每轮最多8，经减至12/13也常未作用到真正堵点。L1在**实际可推进旧repair ready rows>16**时才追加一次至多4行数学量子；L2直接在实际8个Original大TCP包生成席位上借最多4席供真实修复，保留FIFO、必要ACK/重传头部机会及已开组合理尾部；不停止所有入口。L3真实守恒：
```text
terminal = planned - queued - sum(live.job.r)
terminalCopied = actualM4 - sum(live.copied)
missing = terminal - terminalCopied
```
现有TX owner每100ms取样（无逐包新计数、额外定时器）；只有已终结的欠额参与控制，不将排队/飞行债和Stop取消当作亏空或偿还。窗口实际欠额>2%时降低已有bulk生成席位（8起步，最低1，3/4降），连续3个≤1%窗口渐进恢复；低活动有界探测，极端时组尾至多额外1席，避免无限绕开真实欠额。源报文/认证、FEC码型、原TTL均不改变。诊断STOP在清空flight前给出真实终态resolved/missing/cuts/probes、实际让席数、第五量子数学与真实发送增量。

### 未采纳的对端机制

V1/V2/V4通过已有被认证Game kind0控制发真实接收Middle压力/实际处理能力，40ms refresh、200ms调节，既不信任未认证外层ACK，也不用15s Health测量周期。发送端只限制新bulk来源而保留重传/ACK/稀疏UDP及FEC；真实M4正回执才计控制发送。V2限制过保守，V4取消已受限吞吐反复下调、只按持续拒收降额、深队列单独hold和稀疏反向不建gate，仍无足够双方向收益。候选保留为可审计detached源码与Actions证据；选定本端source剔除了对端新控制协议、owner/epoll等改动，不把实验代码关着堆进产品。 
## Normal 实测（same source显式0/1，exact TCP/Stop）

native build `4d7bdcb1bb25975cfc53814d702b003f26cf5025`: Action [52412743284](https://github.com/lly8666/wbd-next/actions/runs/52412743284)，两架构完整no-probe生产构建与每arch 42 targeted 单测全部绿。35s正式业务，每组2个TCP、4个低速UDP+直连对照/ICMP，真实RAW vs routed AF_XDP TX证明（两者接收均AF_PACKET），cgroup 4ms周期，只限WBD进程，同一runner未限速A实测校准65%，不限制业务源/物理线路。

| 发送端CPU受限 | TCP A→B Mbps | 真M4计划兑现 A→B | 发送CPU s/outer GiB A→B |
|---|---:|---:|---:|
| x64 RAW F2 ↑ 0.648核 | 500.27→481.74 (-3.71%) | 535458/629377=85.08%→605628/605628=100% | 7.436→7.407 |
| ARM XDP F2 ↓ 0.649核 | 353.44→339.29 (-4.00%) | 390932/448107=87.24%→430479/430479=100% | 10.052→10.117 |
| ARM XDP F3 ↑ 0.768核 | 528.69→518.51 (-1.93%) | 781133/883231=88.44%→866564/866564=100% | 7.461→7.287 |
| x64 RAW F3 ↓ 0.590核 | 181.03→181.66 (+0.35%) | 271323/307603=88.21%→308654/308666=99.996% | 16.291→15.658 |

加权真实修复兑现 **87.238%→99.9995%**；四组UDP零失/入口拒收零。x64 F2独立L消融同一额度500.27→486.43M (-2.77%)，611908/611908真发，双方outer CPU下降。Normal其他档位/Auto健康同机A/B：F1 ARM RAW下行519.17→521.32M、F1兑现98.92→100%；F4 x64 XDP下行427.88→456.40M、F5 ARM RAW上行631.08→635.52M、F6 x64 XDP上行340.04→343.33M、Auto x64 RAW上行290.65→296.49M，真实修复均近100%，outerCPU持平/下降，UDP零失。F0 x64 XDP上行932.67→931.75M，双方业务实际完整且全修复，但A端单次cgroup成员快照不合严格标准，作为旁证而非严格性能配对。

GE20 F2/400ms x64 RAW上行低档非独立随机种子。最初A/B 135.87/50.87Mbps、内重传8.90%/8.85%、RTO 1/8；原样反序B/A/B/A 129.23/23.13/73.43/66.25M、RTO 1/1/1/0，未复现原跌幅。合计3A/3B均值75.08/84.51M；不称显著吞吐提升，也无稳定回归证据。完整证据31/31真实业务、30/31严格（仅F0原臂成员快照异常）。

Action: [52413959412](https://github.com/lly8666/wbd-next/actions/runs/52413959412), [52414855360](https://github.com/lly8666/wbd-next/actions/runs/52414855360), [52415376960](https://github.com/lly8666/wbd-next/actions/runs/52415376960), [52416490008](https://github.com/lly8666/wbd-next/actions/runs/52416490008)。

## Game 本端实际证据

| 工况 | 真实TCP Mbps | 计划/数学/实际M4修复 | 发送CPU/outerGiB | 备注 |
|---|---:|---|---:|---|
| x64 RAW G4 F6 ↓ 0.65核，V1 A→L1 | 44.984→44.574 | 211854/180496/180496→209338/183840/183840 (85.20→87.82%) | 11.770→11.690 | 第五量子28299真实行，仍远未满修复 |
| x64 RAW G4 F6 ↓ 0.65核，V3 A→L→D |46.457→45.456→45.557|218235/185608/185608 (85.05%)→214062/187220/187220 (87.46%)→214380/190339/190339 (88.79%)|11.443→11.542→11.418|真实L2延后3340个turn/12831席，但欠额仍11.21% |
| x64 RAW G4 F6 ↓ 0.65核，V5 A→E |99.176→100.120|443771/443283/443282→449464/449252/449252 (99.890→99.953%)|5.071→5.025|更高处理能力runner，原故障未触发，cap始终8，不作为L3严重欠额因果证据|
| **x64 RAW G4 F6 ↓ 0.35核，V5 A→E** | **31.983→26.232 (-17.98%)** | **154794/113256/113256 (73.17%)→131532/126333/126333 (96.05%)** | **9.826→9.995 (+1.71%)** | 同一1400/4000配额，真实0.349706核; L3 cap min1/max8/final8, cuts6/probes8，terminal resolved131532/missing5199 |

35%补证实际原欠额26.83→3.95%；实际多发13077修复行（+11.55%），expired flight/jobs 4898→823 (-83.2%)。每源实际修复0.956→1.267，计划每源1.306→1.319（没有缩减保护比例伪造兑现）；MTU full4690→3393/partial4633→4965，极端受限的MTU满组率仍不理想。客户端/服务端 outerCPU10.694→10.684(-0.10%) / 9.826→9.995(+1.71%)；有用GiB成本96.22→114.45(+18.9%) /88.41→107.07(+21.1%)。UDP五路零失，Middle拒收0、网关P99 10.3→8.26ms、内重传约0.02→0%。因此**以真实高档FEC保护为主的极端CPU下自适应有意义，但存在明确有用吞吐/满组代价，不声称全消除或免费**。健康和有真实缺额才触发，非固定降档/限速。35%和65%是CPU时间份额，不等价真实弱CPU速度；同cap不同runner的CPU/outer 11.44 vs5.07说明不能横比宿主。

V5健康代表 ARM XDP G2 F3 DOWN 270.25→272.63M，repair近100%、UDP0、outer CPU持平（rowplanner+peer smoke）；x64 RAW G4 F6 GE20 400ms全候选开启90.43→93.98M，repair99.55→99.85%，UDP0、P99 410→408ms，outerCPU双方降；本端adaptive cap6→8、2 cuts/4 probes。后一组含未选peer反馈，**不将组合净收益完全归为单项**。本端选定范围覆盖所有Linux Game Fixed档而非逐档参数；独立严重欠额证据具体只G4 F6 x64 RAW DOWN，其他压力品种、纯高PPS UDP及物理硬件尚未覆盖。

本端初始/消融/最终源码：`4d7bdcb1`、`37d78da7`、`9af964bcde7c8f1140f856205317f9abc5be9ba6`。Action [52414909875](https://github.com/lly8666/wbd-next/actions/runs/52414909875), [52417168495](https://github.com/lly8666/wbd-next/actions/runs/52417168495), [52419419825](https://github.com/lly8666/wbd-next/actions/runs/52419419825), [52420253350](https://github.com/lly8666/wbd-next/actions/runs/52420253350)。

## Game 接收端真实反馈未采纳

均仅接收端同机同配额、两端真实认证控制及额度已用见STOP。以下B=V2/V4同时local rowplanner1、peer1；P=peer1单项。

| 工况/候选 | TCP A→B | Middle refused A→B | 内重传 A→B | sender/receiver outer CPU A→B |
|---|---|---|---|---|
| x64 RAW G2 F6 ↑ V2 server cap0.483 |211.25→211.69M|145864→5303|20.39→0.77%|4.813→5.217 / 2.641→3.358 |
| ARM XDP G2 F6 ↓ V2 client cap0.642 |139.53→99.54M|78757→1128|17.10→0.44%|7.272→8.863 / 5.341→8.695 |
| x64 RAW G2 F6 ↑ V4 server cap0.482 |206.49→188.70M|144886→22213|20.68→3.55%|4.902→5.247 /2.684→3.381 |
| ARM XDP G2 F6 ↓ V4 client cap0.626 |139.52→98.10M|80403→4922|17.47→1.58%|7.212→8.377 /5.112→7.349 |

所有UDP0。V2 x64 useful CPU双方降但ARM receiver useful 36.91→46.81；V4 ARM receiver35.54→40.16，且实际CPU .599→.477低于配额，不能把吞吐代价归为CPU打满。ARM V2 A/B Local mailbox accepted 111464→155749 while Middle475463→341151，说明单纯relay rate反馈引起更碎Local交付/ACK等成本问题，需真实首发调度和Local消纳重新设计；不是继续微调每档反馈。V1 A/P/B retx15.06→7.69/8.07%，虽然真实业务通，server handoff STOP两实验臂缺失，不算strict selector证明；V2以后完整修复回执。以上候选保留实验但不进入选定runtime。

Action [52413959412](https://github.com/lly8666/wbd-next/actions/runs/52413959412), [52416678243](https://github.com/lly8666/wbd-next/actions/runs/52416678243), [52419419825](https://github.com/lly8666/wbd-next/actions/runs/52419419825)。V2/V3/V5 exact build [52415272761](https://github.com/lly8666/wbd-next/actions/runs/52415272761), [52416062643](https://github.com/lly8666/wbd-next/actions/runs/52416062643), [52418308951](https://github.com/lly8666/wbd-next/actions/runs/52418308951)。

## 选定版本与限界

总计69/69真实业务（精确TCP SHA/EOF/native Stop和实际业务，原始Actions artifact），66/69严格（F0一个cgroup快照，V1 Game两个server selector STOP缺失）；分Normal31/30，Game38/36。GE20使用真实外层TCP443选择性弱网，UDP直连与内部业务源不受误限速；无固定随机种子；物理WAN、设备弱CPU、Android/Windows本轮真实业务均未推断。RAW是显式真实IPPROTO_RAW实验路径，Linux产品默认routed AF_XDP TX不变。

默认回退（只为研发验证，不需用户配置）：
- Normal：`WBD_H3319_FEC_ROW_PLANNER=0`。
- Game Fixed完整回退这轮本端机制：`WBD_H3319_FEC_ROW_PLANNER=0 WBD_H3319_GAME_SOURCE_DEBT=0 WBD_H3319_GAME_REPAIR_ADAPT=0`。
- 选定源码只有7个本端FEC文件（带Linux guard及既有真实计数）；没有`PEER_PRESSURE`选择器或新控制wire。Main未改。
- 选定源码 `3b0c74563a3ad06fbd7be001f800accd2d1572d4` 的正式双架构no-probe release构建2/2、各43项targeted单测全部PASS：[52420947317](https://github.com/lly8666/wbd-next/actions/runs/52420947317)。性能数据来自前述同逻辑显式开关的精确候选；选定源码只构建/单测，不虚报再次实测业务。

原始收据归档 [Normal](../../evidence/M0/H3319-NORMAL-ACTUAL-RESULT.json) / [Game](../../evidence/M0/H3319-GAME-ACTUAL-RESULT.json)。每臂外层字节、包、处理CPU、有用CPU、实际计划/生成/M4、队列、quota、Stop/clean-up和原始Actions job ID独立保存。实际M4是真实本机驱动复制证明，非公网对端收到保证。
