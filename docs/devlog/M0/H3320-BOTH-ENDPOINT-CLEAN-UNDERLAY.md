# H3320 双端低 CPU / 原生清洁链路复核 Game 对端反馈

日期：2026-12-29 UTC。H3319 产品基线 `27de6ebfba1d3adbd9dc5b5360a3dea37d4dd9ae`；本轮仅审计，不改产品默认或源码。选定 H3319 本端机制保持原样，对端反馈实验仍未采纳。

```feature-impact
{"kind":"none","ids":[],"reason":"Audit only: controlled dual-end CPU quotas with native noqueue clean veth and scoped link-loss proof, compare prior exact H3319 peer feedback candidates without changing production runtime or defaults."}
```

## 要回答的问题

H3319 ARM64 Game2 F6 下行对端反馈能降低内部重传，但有用TCP下降约25–30%、单位外层CPU开销上升。过去是Linux ARM64原生runner的网络命名空间/veth/AF_XDP COPY，不是Android模拟器。原ARM V2/V4无反馈受限臂有AF_PACKET接收丢包546/2895688及152/2909307，反馈臂为零，虚拟接口计数无丢；另原GE=0夹具仍安装zero-impairment netem（262144队列），虽无损伤/限速，仍增加软件排队。H3320专门排除两端之外的已观测链路层丢包和宿主CPU饱和，判定原性能退化是否仍存在。

## 测试合同

- 原exact no-probe Linux artifacts：V2 `c2c6f00c1e81e77405b1c4f00f036e6911ca08e7` build [52415272761](https://github.com/lly8666/wbd-next/actions/runs/52415272761)，V4控制器所在V5 `9af964bcde7c8f1140f856205317f9abc5be9ba6` build [52418308951](https://github.com/lly8666/wbd-next/actions/runs/52418308951)。不重编产品。本端rowplanner/debt/adapt selector关闭，仅A peer=0、P peer=1。V2、V4各配额不同，**只比较同机同源A/P**，不跨版本/runner推断因果。
- H3320 fixture `571c054831ea4da6a1dff8e63df877c6404716ce`。清洁链路四段veth端点 c/wan0,r/rc0,r/rs0,s/wan0 均原生noqueue、无tc filter/netem/rate/delay/loss/整形。4ms CFS process quota，同机A-base未限额仅校准实际两端CPU（不是正式因果臂），A/P双方冻结同一份额：V2 sender45%/receiver30%，V4 sender35%/receiver25%，最低0.25核。客户端/服务端分离affinity，实际quota/成员/throttle与宿主每核busy/softirq/steal留存。2TCP+4低速UDP+直连UDP/ICMP，35s正式实际业务、SHA/EOF/Stop。
- 正式35s边界readback各veth link RX/TX drop/errors与qdisc drop及过滤配置，整个认证owner AF_PACKET PACKET_STATISTICS每lane socket drops，host-global softnet dropped/time_squeeze独立（不把全局值归给隧道）。四段逐一读计数的边界跨度约20–50ms，TX/RX差正负≤842，只是非同步采样/在途，不作为丢包计数。只有严验且scope链路/接收socket零已观测丢包对用作纯端点结论。
- [52429191564](https://github.com/lly8666/wbd-next/actions/runs/52429191564) 初次夹具局部变量遮蔽全局helper，0 load样本，不能作为产品测试。只改名后有效[52429454698](https://github.com/lly8666/wbd-next/actions/runs/52429454698)。所有4组12臂实际TCP交付/owned Stop通过，11臂严格（ARM V2 P的client cgroup成员瞬时不严）；8臂正式双cap中7臂scope链路+socket零丢，全部宿主softnet dropped/time_squeeze=0/steal=0、UDP零丢；正式核心busy峰值≤48.6%、softirq峰≤21.6%，不是宿主打满。8/8 M4 not_proven_copied=0/no_same_turn_m4=0，ARM各臂AF_XDP published=completed/full=0/pending=0。

## 真实配对结果

| 工况 | 固定程序CPU sender / receiver 核 | TCP A→P Mbps | Middle拒收 A→P | 内层重传 A→P | sender outer CPU s/GiB | receiver outer CPU s/GiB | 资格 |
|---|---:|---:|---:|---:|---:|---:|---|
| ARM XDP DOWN V4 | .350/.251 | 57.06→40.57 (−28.91%) | 7954→1598 | 4.500→1.264% | 8.122→8.872 (+9.23%) | 6.230→7.712 (+23.79%) | 双臂strict且全部scope zero drop |
| ARM XDP DOWN V2 | .450/.305 | 103.02→79.68 (−22.65%) | 47921→570 | 14.199→.246% | 4.858→5.320 | 3.668→5.179 | A AF_PACKET client765；P client cgroup membership不严，非纯因果 |
| x64 RAW UP V4 | .350/.250 | 105.43→105.63 (+.19%) | 0→0 | .021→.016% | 5.350→5.327 | 3.818→3.798 | 双臂strict且链路全零；A没有实际接收瓶颈，不能说修复了压力 |
| x64 RAW UP V2 | .450/.250 | 57.67→51.17 (−11.27%) | 22→0 | .020→.019% | 12.316→13.490 (+9.54%) | 6.842→7.595 (+11.01%) | 双臂strict且链路全零，原实际拒收很少 |

所有正式双cap UDP五路零失。关键ARM V4纯链路A/P中，双方真实cap冻结350/.251核，实际sender .327→.245核、receiver .251→.213核（反馈后未用足），网关Ping P99 29.3→19ms，发送端有用GiB CPU 46.943→49.215、接收35.999→42.783；单位百万外层包发送8.239→8.451(+2.57%)、接收6.320→7.347(+16.3%)，故不只是包长改变造成outer字节分母变化。Middle实际拒收率7954/(193968+7954)=3.94%→1598/(139590+1598)=1.13%；Local/Middle入队比例72994/193968=.376→62623/139590=.449（约+19.2%），提示节奏/本地ACK交付批处理开销问题，需要另做因果定位，非唯一原因定论。发送端真实修复M4为279249/279340→196276/196276，发包环无未确认和丢包；反向客户端112221/125626→95631/104144，低CPU下反向FEC实际生成欠额不归给中间虚拟链路。

## 判断

清洁链路、双端较低CPU、无观测中间丢包/宿主饱和时，ARM V4的吞吐劣化（−28.9%）和outer CPU成本增加仍与H3319约25–30%同向。故**中间模拟/虚拟链路可观测丢包不是主要解释**，并非证明所有物理/硬件/调度细节完全相同；不把不同runner的基础速度差当产品差。对端反馈实有降重传/延迟的收益，但效率代价仍未达标，维持不默认且不在选定产品中引入它。优先应查实际首次生成和客户端Local批处理/ACK交付，避免继续按档位/固定速率调参。纯原生Linux虚拟链路，不外推至未测试的Windows WSL/Android AVD/物理手机、公网。

[全12臂机器收据](../../evidence/M0/H3320-BOTH-ENDPOINT-CLEAN-ACTUAL.json)，原Action artifacts包含35s实际过程及完整native log。此为审计，无新增候选、不再次重跑、不改变H3319选择。
