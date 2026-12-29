# H3323 真实消费信用反馈储备复核及 Windows 共享接线候选

日期：2026-12-29 UTC。基线 `66235f50dc09ac80c6392291b24d683eed5a90f8`，继续[H3321/H3322](H3321-H3322-FIRST-DATA-CONSUMPTION-CREDIT.md)。**选定产品仍仅保留H3319本端FEC协调；本轮全部对端信用候选不默认、不修改生产运行路径。**

```feature-impact
{"kind":"none","ids":[],"reason":"Archive detached reserve-floor and shared Windows sender candidate qualification, no production runtime or defaults modified."}
```

## 有限改动与测试

H3322真实累计消费信用在x64 UP减少内层重传但ARM DOWN有较大吞吐/接收单位成本退化。其活跃信用储备或低于一个实际40ms消费周期。本轮只检验信用空档假设：在完全相同的首次DATA扣费/实际after_read消费/认证累计frontier之上，将接收端储备下限改为2×实际40ms消费（当前采样及平滑估计较大者）+32MTU，压力时不能向下缩小；连续有效空闲样本且有真实mailbox空位时才能有限恢复；上限8MiB/已有sender bank16MiB。没有按FEC档位参数、固定Mbps、时间自动发放信用、重传/ACK限制或新的数据队列。

- exact source `f68bc07c49ccb64a4702df4916f2a9c157030007`；Linux x64/ARM64 clean no-probe release及各49项 targeted 单元测试全通过，[52436685631](https://github.com/lly8666/wbd-next/actions/runs/52436685631)。
- [52437646636](https://github.com/lly8666/wbd-next/actions/runs/52437646636) 原生双端清洁链路，x64 RAW Game2 F6 上行（A-base/A/P），ARM XDP Game2 F6 下行（A-base/P/A）。同一源码、同机A-base校准后正式冻结双方4ms CFS额度。A两实验旗标0（真产品基线），P `WBD_H3321_FIRST_DATA_CREDIT=1`、`WBD_H3323_PEER_FIRST_CREDIT=1`，H3319本端三项均1。35s实际2TCP、四低速UDP、直连UDP及ICMP、真实SHA/EOF/Stop。
- 6/6严格实际PASS，四正式臂各4段原生noqueue/link/qdisc + 全auth AF_PACKET scope均无观测丢包，宿主每核busy max ARM≤34%、x64≤48%、softirq≤15.31%，没有宿主核心饱和；全host softnet dropped=0（ARM P单次host-global time_squeeze=1，不归因特定隧道）。UDP五路0缺失，真实M4 not_proven/no_same_turn均0。ARM Ping两正式臂均90/93，x64均90/90。

## 同机真实结果

重传率统一为内层重传字节/首次DATA字节。outer CPU s/GiB按双方正式窗口实际WAN TX+RX字节分别计算。

| 工况 | TCP A→P Mbps | 内层重传 | Middle首类拒收 | sender outer CPU s/GiB | receiver outer CPU s/GiB | short P99 ms |
|---|---:|---:|---:|---:|---:|---:|
| ARM XDP DOWN | 52.674→49.327 (−6.35%) | 3.446→2.129% | 5606→3121 | 8.898→9.653 (+8.49%) | 6.824→7.410 (+8.59%) | 80.18→50.01 |
| x64 RAW UP | 110.031→107.051 (−2.71%) | 14.772→15.930% | 53987→53626 | 5.028→5.067 (+.78%) | 2.815→2.837 (+.78%) | 30.19→456.22 |

- ARM cap sender/receiver .35/.25核，实际A .32559/.24971、P .32529/.24971；useful CPU/GiB 50.60/38.80→53.91/41.38；两个长流最大gap40.5→51.1ms。语音RTT P99约36→29–32ms，仍未抵消两端单位成本上升。
- x64 cap .55/.25，实际两臂 .44647/.25；useful CPU/GiB 33.55/18.78→34.47/19.30，长流最长交付gap111.6→496.1ms；两工况所有长流均无0交付秒。x64 UDP小流稳态零丢，但short TCP长尾明显恶化。
- 主向FEC真实copied/planned：ARM A254077/254157→P234627/234679；x64 A618427/618429→P612941/612943，仍近100%。反向在CPU压力下 ARM88.92→86.16%、x64 92.88→93.58%，不误报全双方向满兑现。
- **真正实际gate/消费账本守恒**：ARM sender实际gated generated218399474 B=used，granted219784206=used+discard1384732+bank0；receiver core consumed218726400=sender total first generated, credit+probe+seed记录无重复偿还。x64 sender generated471068080=used，granted472577076=used+discard1508996+bank0；receiver core consumed471663616=sender total first generated。
- ARM receiver headroom347300→1209728，恢复862428B，态内reserve floor最高1925758B；x64 headroom524288→1206004，恢复681716B，reserve floor最高2573108B。两接收端累计withheld=0，两个sender观测zero balance区间0，真正首次DATA blocked仅33/108次。该zero指标是owner采样余额，不是所有等待时长；但同时看真实扣费和拒收，可明确本轮已大幅减弱实际背压，并未有效解决接收压力。

不同runner/版本的绝对基础吞吐不是配对因果证据。这里仅做每组同机A/P，不能把H3323绝对吞吐高于H3322归于新代码。

## Windows 条件试验

已准备一个**不进产品分支**的共享候选 `d4dd60e6953dcfe92deefdcf220864b7f93f87f2`：将sender-only cumulative bank机械提取到共有 `v4_native_health::PeerFirstCreditBank`，原Linux发送grant/settle主体保持相同；Windows Game native TX接相同认证kind0反馈，Middle首次生成扣费和unlimited观察与Linux共用core。仅当两个冷实验开关同时打开才启用，Normal/WinXDP及WinDivert驱动、C4、H3314/H3315修复逻辑未修改。Win和Linux x64同源clean build [52437720123](https://github.com/lly8666/wbd-next/actions/runs/52437720123)、[52437720209](https://github.com/lly8666/wbd-next/actions/runs/52437720209) 均PASS。Windows正式包ABI 99/99、GUI selftest477、共享5项针对单测通过，artifact `18110795156`（13,946,314B ZIP，SHA256 `16a10e5e461d2418aa6d9fa783d01d3ea49a8fb312f99784e19dd75c4d01bad9`）；只是隔离候选，不作为用户最新正式默认包。拟验收夹具 detached `1f6299d81b39a2f620b0f7636d3001909f2bd93c`，仅WinDivert Game2 F6 IPv6上行，复用历史实测夹具，同一精确包、真实Windows Job Object硬CPU额度+WSL CFS、真实M4/业务/链路证据；**没有启动Windows业务实验**。H3323 x64真实接收拥塞未改善且short长尾恶化，ARM成本不达标；继续测试该已证实不充分的控制规律没有足够价值。没有结论称Windows受到修复。

## 最终判断

正确的背压位置与可复用账本已经证明（H3321–H3323，20/20真实strict arms）；不能把首次生成与真实消费对齐等同于解决背压。H3321限额节奏过紧；H3322部分工况有效，却让ARM闲置发送资源；H3323大储备使几乎不阻塞，接收端仍满负荷、拒收/重传依旧。根因是需要将**反馈往返储备**与**允许新增在途工作量**分离，而不是一个统一的reserve floor补偿全部。实际首次DATA量也不是FEC、重传、ACK和本地交付全部处理成本，因此还不能由字节credit直接保证接收CPU稳定。下一轮若继续应从以实际接收服务/排队年龄决定全局拥塞窗口或工作信用出发，并保持反馈储备独立；高RTT真实公网还需要另证。本轮不继续调窗口或每档，所有对端候选保持非默认。

[全部6臂机器收据](../../evidence/M0/H3323-RESERVE-FLOOR-ACTUAL.json)；原Actions artifact保留完整native日志、进程配额、正式窗口、业务时间序列与底层证据。
