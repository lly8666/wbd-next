# H3321–H3322 真正首次数据生成及累计实际消费信用实验

日期：2026-12-29 UTC。基线 `66235f50dc09ac80c6392291b24d683eed5a90f8`（H3319本端FEC修复协调已默认启用，H3320纯链路证据）。**仅实验，未改产品默认**。

```feature-impact
{"kind":"none","ids":[],"reason":"Audit and archive detached actual first DATA/consumption credit candidate evidence; no production runtime or defaults modified."}
```

## 架构、范围

H3320已经确认在双端真实低CPU、无netem、无观测虚拟链路丢包时，ARM Game对端反馈依然造成约29%吞吐下降、接收outer CPU/GiB上升24%；故本轮不再调整外围固定速率/档位参数，而直接约束Rust Middle首次DATA生成。

- H3321 core `3a31393aec84edee6f18a9625fc4d77cacddef6c`：仅Middle首次DATA生成精确扣减payload；不改变TCP ACK/重传、FIN、persist、FEC、CC状态机或Local CUBIC。一份owner-scoped轻量信用，非逐流/逐包跨线程锁；余额不足时复用native timer未来deadline，不丢弃真实业务。认证Game对端压力/速率反馈 `c9a887cd87543f82df61891057c907023b0d22d3`，4ms重试、20ms burst等约束。Core和反馈独立冷实验旗标，基线均关闭。
- H3322 core `d042ab9d1183f243519aacff3e97e96bd5abd706`：将实际Middle下游消费定义为Conn.after_read成功的字节（client Local接纳、server origin socket真实write），不是收到的外层包、首次生成量、内部重复传输、入口接纳或已提供但未消费的payload。观察旗标支持unlimited模式，无流控仅观测。认证累计消费反馈 `4cc1ba72da4f1b6790674990adceb2f4331719ef`：epoch/seq/frontier只允许真实增量、重复/倒退/重启不能误授全部历史；有界seed重启、16MiB安全bank、健康空闲席位探测独立记账、1s失效释放、8ms owner retry。没有定时自动补充信用或固定Mbps，原ACK、重传、FEC路径不受信用剥夺。Receiver gate仅受真实持续压力触发，超过1%拒收时只在储备下限以上保留部分新增信用。
- 候选限定Game/Linux NativeTCP owner路径；不代表普通Normal或Windows已接线。Windows shared Rust TCP可复用core，但收发owner/Health接线需要另行验证。

## 实验合同

- H3321 exact `fd02b8f394359a0480211219c945f00ce028e4a9`, clean no-probe dual arch build及47 targeted tests/arch [52431671470](https://github.com/lly8666/wbd-next/actions/runs/52431671470)，实际测试[52432867153](https://github.com/lly8666/wbd-next/actions/runs/52432867153)。
- H3322 exact `6fc80d8c767c0fa0210731d8f01e3ee2657a792b`, clean no-probe dual arch build及48 targeted tests/arch [52434275263](https://github.com/lly8666/wbd-next/actions/runs/52434275263)，实际测试[52435385253](https://github.com/lly8666/wbd-next/actions/runs/52435385253)。
- 原生4段veth noqueue，无tc滤波器、netem/限速/延迟，双方4ms CFS独立真实进程CPU额度（ARM sender .35/receiver .25核、x64 .55/.25核，同机A-base校准）；2TCP+4低速UDP+网关Ping+直连控制，35s正式负载、完整SHA/EOF/owned Stop。每段link/qdisc/errors、AF_PACKET、host softnet、每核CPU独立核查。H3319本端协调全部保持1。A core/peer旗标0，O仅core=1观察不gate，P core/peer=1。
- H3321 6/6 strict、H3322 8/8 strict，所有正式臂4段noqueue link与AF_PACKET零drop。H3322宿主max忙x64≤55%、ARM≤36.11%，softirq≤23.23%；UDP零丢，真实M4 no_same_turn / not_proven均0。样本均为单轮同机对照，不把不同runner跨版本基础吞吐变化当因果。

## H3321 真实首次生成限额 + 速率反馈

| 工况 Game2 F6 | TCP A→P Mbps | 内重传 A→P | 接收Middle拒收 | sender outer CPU s/GiB | receiver outer CPU s/GiB | short P99 ms |
|---|---:|---:|---:|---:|---:|---:|
| ARM XDP DOWN | 58.73→41.08 (−30.05%) | 3.906→1.055% | 7134→1286 | 8.169→9.290 | 6.107→7.699 | 283.6→58.9 |
| x64 RAW UP | 82.91→66.27 (−20.07%) | 2.265→1.914% | 5381→3801 | 9.673→9.611 | 4.586→5.135 | 31.85→16.12 |

两端真实CPU在反馈后未用足。ARM exact actual first payload=peer used181264968B; x64=292744152B。主方向真实FEC M4近100%，两工况长流没有零交付秒，却出现最大交付间隙增大（ARM224→804ms，x6436→484ms）。这证明将gate放入真实首次生成有效减少拒收，却不能证明速率反馈本身高效；不选。

## H3322 真实消费累计信用

| 工况 Game2 F6 | TCP A/O/P Mbps | 内重传 A/O/P | 接收Middle拒收 A/O/P | sender outer CPU s/GiB A/O/P | receiver outer CPU s/GiB A/O/P | loaded short P99 ms A/O/P |
|---|---:|---:|---:|---:|---:|---:|
| ARM XDP DOWN | 48.71 / 49.40 / 39.98 | 1.952 / 2.898 / 1.275% | 2868 / 4381 / 1482 | 9.531 / 9.477 / 8.834 | 7.539 / 7.301 / 8.651 | 45.44 / 60.23 / 93.51 |
| x64 RAW UP | 83.70 / 78.72 / 78.92 | 5.689 / 6.791 / .463% | 14559 / 16572 / 1051 | 8.909 / 9.425 / 8.706 | 4.264 / 4.446 / 4.631 | 47.98 / 35.54 / 18.01 |

- x64 P vs A TCP−5.71%、vs O +.25%; sender实际.522→.433核、receiver .250→.230，useful CPU s/GiB 51.45→45.19/24.62→24.04；双流约176/169MB，比A153.7/212.5MB均衡，最长交付gap107ms，没有长流零交付秒。真实sender总生成348259328B=receiver consumed，peer credit 348103633=used347606328+discard497305+bank0，gated payload=used。
- ARM P vs A TCP−17.92%、vs O−19.07%；sender实际.315→.241核、receiver .249→.236，useful CPU s/GiB 52.90→49.08/41.85→48.06；长流最大gap119.5ms（A36/O40），没有零交付秒。Receiver consumed176652288B=sender total generated；credited175507714/withheld1027034/seed278536/probe825664/frontier176611914，sender gated used176391088+discard220826，真实账本守恒。
- 两组主方向FEC真实M4仍近100%。x64已观察到降低重传和总CPU、仅小幅吞吐损失的方向性收益；ARM尽管比H3321速率版更接近目标，吞吐及receiver CPU/outerGiB仍未达标。**不选择为默认，不继续按档位微调。**
- 可能原因之一（待后续证据）：ARM活动期间初始seed+空闲探测−扣减仅约77KiB，低于40ms窗口实际约200KiB消费；可能反复信用不足影响batch。x64估计约309KiB vs约400KiB。仅是可验证的反馈往返储备假设，不能当已证实原因。

## 原始证据

[H3321全部6臂](../../evidence/M0/H3321-FIRST-DATA-CREDIT-ACTUAL.json)；[H3322全部8臂](../../evidence/M0/H3322-CUMULATIVE-CONSUMPTION-CREDIT-ACTUAL.json)。原Actions artifacts保留完整native日志。各候选为独立可定位SHA，不变更主实验分支的产品功能默认。
