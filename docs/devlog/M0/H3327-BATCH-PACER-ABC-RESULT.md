# H3327 自然批量授权与实际结算：跨端背压执行粒度复核

日期：2026-12-29 UTC。产品基线 `98a429d194789307b7f52184d5fb2689404e504a`（H3319本端FEC协调为默认，H3325/H3326对端试验未默认）。此为一次明确的架构优化验证，不按FEC档位/速率参数反复试跑。**结果未达通用目标，H3319仍是默认。**

```feature-impact
{"kind":"none","ids":[],"reason":"Archive same-source H3327 A/B/C actual batch pacing and denominator reconciliation; no production runtime or default change."}
```

## 指标口径与H3326原始证据

用户指出另一个agent的x64单位CPU +0.4%与此前报告+29/+23%不同。两者均正确，分母不同：

| x64同期同机 H3326 A→P | 实测 |
|---|---:|
| 双端实际CPU秒 / 核数 | 23.68→24.39 / .69647→.71735 |
| 有用TCP速度 | 106.915→109.711Mbps (+2.61%) |
| 单端实际WAN收发总字节 | 3,132,930,231→约2,537,150,000 (−19.0%) |
| 双端合计每有用GiB CPU秒 | 53.842→54.057 (+.40%) |
| 双端分别每实际外层GiB | sender5.199→6.725 (+29.3%)；receiver2.917→3.597 (+23.3%) |
| 双端合计每外层GiB | 8.116→10.322 (+27.18%) |

用户此前要求按实际外层速度评价单位处理成本（实际包含真实FEC/游戏冗余/重传/ACK），因此先前报告采用后者。应用实际效率也必须同时展示：x64 H3326有效业务CPU几乎持平，而外层实际处理效率降低。由于减少大量重传及重复工作，分母自然缩小；单位外层packet成本也上升，不能只用分母变化解释。ARM实际双端CPU核 .577→.596 (+3.4%)，有效业务吞吐−21.5%，合计每有用GiB 83.86→109.83 (＋31.0%)，是本轮必须解决的弱CPU退化。

独立复核H3326真实Game RX owner**整个认证寿命约62s**的批读、空读及线程CPU（不是35s正式业务CPU窗口，不直接用作墙钟因果比例）：

| 主数据接收端 | ARM A→P | x64 A→P |
|---|---:|---:|
| 实际批读观察records | 930264→604456 | 2123155→1664587 |
| batch calls | 191213→270360 | 312996→347137 |
| empty calls | 40143→130992 | 28757→86495 |
| 每次非空批读records | 6.158→4.337 | 7.470→6.386 |
| 每百万实际batch records接收线程CPU秒 | 3.856→5.487 (+42.3%) | 2.237→2.571 (+14.9%) |

H3326的控制包仅178/181，真正成本来自本机生成/公平等待和批量变碎。ARM真实发送进程CFS被throttle7431/8495周期，x64 sender仅170/8500；因此弱CPU调度暂停与原1ms burst补偿上限是有依据的ARM假设，而不是CPU架构归因，x64不能用sender CFS解释。

## 单一有依据的架构候选

- A原产品H3319路径，B H3326逐首发共享GCRA与公平等待，C新增批量授权；同一精确源码/二进制、A实验开关0/B旧实验1且batch0/C实验1且batch1。B/C保留接收端真实消费、低频认证反馈、真实rate控制，测试只改sender执行粒度。
- 不给已进入TCP scoreboard的数据二次限速，不改变BBR/rwnd/ACK/SACK/RTO/retx/TLP尾包恢复、UDP、FEC修复时限与真实M4 receipt、驱动或协议。
- 在现有Conn真实新DATA发送轮中懒授权可用1–4个MSS，不等凑批；本地临时额度检查快路径，实际生成后一次返还未用额度/结算实际bytes和packets；共享公平轮转在自然批次边界、无竞争借用全部空闲，保持有界虚拟时钟速率约束；真正无可用额度时复用最近实际资格与现有deadline，不新建OS定时器、payload队列或全流扫描。C有界补偿上限最多4ms/16MTU，而B原1ms；仅真实elapsed，不周期固定重置或凭空补额。
- 只跑同机A-base标定+A/B/C，ARM XDP Game2 F6 DOWN和x64 RAW Game2 F6 UP，双方真实独立4ms CFS额度，原生clean/noqueue、四段veth+AF_PACKET等scope零丢、host CPU不饱和，35s真实SHA/EOF/Stop、多长流/短流、UDP/Ping、真正M4/FEC修复。正式同时输出双端CPU/有用GiB、各端CPU/outerGiB、CPU/Mpackets，以及认证owner寿命RX calls/empty/批量/接收线程CPU/record、真实首发/结算/公平/等待证据。B/C用于解释粒度优化，A/C用于真实产品价值，跨runner绝对值不当因果。
- 目标：业务吞吐≥A95%，双端有用GiB CPU≤A105%，内重传尽量<1%，外层CPU处理效率/批读成本下降或明确解释；小流、长流公平、FEC真实修复不恶化。未达到不扩散默认；达到后才有理由另验真实400ms RTT/GE20及健康负载。

## 实施、构建和严格资格

候选精确 `cdbaab8c8582ef4694b18b7500f6433d546ce7fb`，parent H3326 `0d0f3a74df44fb4e951856e8c0345147afe2cffa`。仅改 `v4_rust_tcp/pktkit/vtcp/conn.rs`、`linux_owner.rs`、`flow.rs`。Batch reservation为真实Conn同步flush栈内状态，公平和债务在批次边界结算，授权后per-segment不再访问TLS/HashMap/GCRA计算。TLP单段真实结算，拒绝仍保留原尾重传。C nonhead共享真实队首资格，已就绪但未处理时复用1ms原生调度机会；不等待凑满，不创建额外timer。B旧运行路径原1ms/2–16MTU，C bounded4ms/2–16MTU，保留原TCP约束。

Exact [dualarch clean build 52454801204](https://github.com/lly8666/wbd-next/actions/runs/52454801204) 成功，无production probe；原43 + H3325 9 + H3326 4 + H3327 5 =61 targeted tests per arch，C新增真实部分结算/unused、bounded debt & rate change、热流2/8公平、Conn缓存无假首发、TLP sent与fallback。Actual [52455575708](https://github.com/lly8666/wbd-next/actions/runs/52455575708)，fixture `e63111aa`；ARM A-base/C/B/A（XDP DOWN）、x64 A-base/A/B/C（RAW UP）；同一exact包，H3325首发/反馈开关A=0，B/C=1，`WBD_H3327_BATCH_PACING`仅C=1，H3319本端三项保持1。A-base只校准，两组正式独立CPU额度 .35/.25及.55/.25，4ms CFS真实成员/配额readback通过。

8/8 strict实际业务，16条长TCP exact SHA/EOF/owned Stop，全正式臂4段原生noqueue/veth/qdisc、auth AF_PACKET scope zero loss、host softnet drop/time_squeeze均0；host核心最大busy ARM≤36.74%、x64≤59.44%，非宿主饱和。四低速UDP各2250/2250、direct225/225，全部零丢；主/反方向真实M4_CLOCK no_same_turn/not_proven=0。两组不同runner的绝对基准不横向比较。

## 真实A/B/C

重传率为内层重传字节/首次DATA字节（不含FEC或20ms副本）；CPU/useful GiB为**正式实际交付业务字节**算双端进程CPU，非估计速率分母；outer CPU s/GiB为各端实际双向WAN字节。

| 指标 | ARM A / B / C | x64 A / B / C |
|---|---:|---:|
| 业务TCP Mbps | 54.762 / 44.171 / 44.527 | 78.113 / 83.123 / 79.964 |
| 双端进程实际核数 | .57147 / .59765 / .56824 | .77500 / .79882 / .77971 |
| 双端CPU/useful GiB | 87.079 / 112.903 / 106.490 | 82.790 / 80.192 / 81.365 |
| sender CPU/outer GiB | 8.531 / 11.825 / 10.735 | 9.644 / 10.488 / 10.526 |
| receiver CPU/outer GiB | 6.607 / 8.469 / 8.398 | 4.593 / 4.786 / 4.959 |
| 内层重传率 | 2.933 / .165 / .211% | 5.303 / .0128 / .0995% |
| Middle拒收 | 4934 / 105 / 193 | 12219 / 8 / 192 |
| loaded short P99 ms | 50.56 / 15.77 / 24.58 | 448.49 / 23.10 / 30.15 |
| 两长流min/max交付比例 | .806 / .954 / .542 | .719 / .788 / .651 |
| 最差长流最大gap ms | 32.37 / 32.36 / 25.08 | 59.34 / 18.30 / 23.66 |
| Ping P99 ms | 28.8 / 12.0 / 15.5 | 20.0 / 16.7 / 11.5 |

- ARM C→比B吞吐+0.80%，双端单位业务CPU−5.68%，sender/receiver outer成本−9.21%/−.83%；但C相A仅81.30%有效吞吐、单位业务CPU+22.29%、outer成本+25.83%/+27.12%，未达到95%吞吐/105%成本目标。C总CPU实际与A基本相同，说明单单减少发送端尝试仍不能恢复本系统弱CPU有效处理量。两长流C126.33/68.47MB，较B98.87/94.37MB公平退化但最长停顿仍低。
- x64 C试验自身较A吞吐+2.37%、单位业务CPU−1.72%，B较A+6.41%、−3.14%；C比B吞吐−3.80%、单位业务CPU+1.46%，outer sender/receiver比B+0.36%/+3.63%，fair和short P99变差，说明C不是稳健取代B的改进。C两流211.95/137.89MB。两工况均不发生完整零交付秒。
- 主向FEC真实plan/math/M4 copied ARM A260953/260938/260938 B203284/203268/203268 C204691/204683/204683；x64 A381446/381444/381442 B366784/366776/366776 C354357/354357/354355。MTU full组 ARM79.70/83.86/86.41%、x6487.72/93.69/93.54%；反向copied/planned ARM89.65/97.48/96.86%、x6490.78/98.99/99.00%。没有靠牺牲FEC修复获得低重传。

## 批量执行、真实结算与RX证据

C确实真实启用，而非selector误测：ARM grant65469次、150425个首发包（平均2.30包），reserved227121872 = used196444160 + unused30677712B；x64 grant93525次、270333包（平均2.89），388160381 = 353043456 + 35116925B。两组sender actual first generated bytes完全等于对端core after_read实际消纳；paced bytes195664194/352103136，非空活跃rate真实；峰值授权5272字节/4packets，仅本次样本的payload；批量未预扣未生成包。C shared retry ARM50439/x6442340、coalesced1201/1896；公平轮转B→C ARM93168→56567、x64110364→54422。

| 机制 / RX owner lifetime | ARM B / C | x64 B / C |
|---|---:|---:|
| 真正blocked attempts | 190590 / 111394 (−41.6%) | 217658 / 104602 (−51.9%) |
| cached deferrals | 129999 / 103559 | 155261 / 102924 |
| 所有retry申请累加秒（非wall） | 31.18 / 56.88 | 28.46 / 44.82 |
| 主receiver非空batch records/call | 3.956 / 4.042 | 7.312 / 6.772 |
| 主receiver empty calls | 131714 / 99376 | 33817 / 51425 |
| 主receiver线程CPU秒/百万records | 5.633 / 5.091 | 2.714 / 2.860 |

A主receiver非空batch/CPU per Mrecord分别ARM6.069/3.886，x646.810/2.723。RX统计为整个认证owner lifetime，不套35s正式窗口分母。C ARM减少重复尝试，略缓解接收空读和单record处理成本，却仍未恢复原生A的天然batch；x64反而比B更碎（反向client接收线程CPU per Mrecord A/B/C7.88/4.15/11.72）。实际单位百万外层包CPU ARM sender A/B/C8.461/11.176/10.171、receiver6.553/8.004/7.957，x64 sender10.666/11.689/11.833、receiver5.079/5.333/5.575。不能把全部变化归因于一个代码热点或外层GiB分母；跨端pacing仍会改变业务事件/批次/FEC工作组成。

## 收口判断

按成熟架构之后从逐回调GCRA到公平轮转再到批量授权，功能性降Middle拒收/重传、短流延迟、FEC兑现已获明确证据；本次同机A/B/C证明更粗粒度的1–4MSS授权能降低一半级别的pacer实际检查数量，却仍不能共同恢复ARM吞吐/效率和保持x64原B收益。最大的系统问题并非反馈包数或固定窗口参数，且不能简单证明增加4ms补偿或减少HashMap就是完整解法。**H3327不选默认，未继续调其它档位、窗口、RTT，也未启动Win或健康线路扩展。** 产品默认仍H3319，本轮已授权的一个架构优化机会结束。H3326/B是可定位实验候选，不等于正式特殊工况开关已推广。

[8/8完整机器收据](../../evidence/M0/H3327-BATCH-PACER-ABC-ACTUAL.json)；原Actions artifact保留实际业务、CPU、链路、控制、M4与FEC日志。
