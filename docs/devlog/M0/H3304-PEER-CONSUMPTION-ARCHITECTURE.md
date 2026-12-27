# H3304 会话级接收消纳反馈设计与独立模块准备（未接入业务）

2026-12-27 UTC. H3303 中央产品 `68cefb9adee365724ce225c3807bdb0cbd433d24`。H3303 实验事实、真实 H3302 Linux/Windows Down/Up、H3172/3175/H3300 证据已见 H3303 报告。当前不是新协议已实施或性能通过。

## 缺口与历史边界

TCP Middle 的每 flow BBR/ACK/SACK 和真实可读写 TCP rwnd只知道该 flow，且不能后退已广告右边界；共享入口拒收发生在进入 Conn.receive 之前。驱动正提交/copy/complete是本机物理层回执而非 peer 实际接收、真实 FEC候选或 Middle/应用消纳。1024×1375×8/0.4s约28.2M，不可把瞬时邮箱容量当会话网络flight上限（300M@400ms需15MB BDP）。

Linux H2907 progress-aware RTO主要解决长暂停（RTO476→77，个别 Fixed UP真实重传字节−27.4%），H2909/2940后强FEC的0.46–0.95%并非从10%入口丢包用重传参数压低。H3172/3175历史单向下行、相对有余量的接收端，2×80、8×20、8不限真实重传中位0.065/0.094/0.425%；8流server反向ACK入口拒并不等于DATA丢失。H3300 ARM独立物理核将client Middle拒190031→0、下行7.20→0.168%，因果是消纳。Win/Linux共用Middle恢复。H3066/3068 Win idle repair实际copy88.51→99.90%，过期组478→10；H3070 Win MSS已对齐。H3303当前实际repair copy≥99.97%，剩余压力是Win物理提交/WSL路径及peer Middle，不能回退共用恢复策略。H3303 R1真物理32槽不稳定。另一个尚待直接隔离实测的本地差异：Win最多77物理记录/turn、Linux普通32 total且fresh/repair/真实反馈共同预算；不可将单轮业务预算与真物理环容量或实际线速突发混同。

## Proposed low-cost authenticated feedback, not 15s keepalive control

1. Receiver sampler：共用 `v4_ingress_fair::WorkRx` 在已有锁内 O(1) 累计 admitted/served/refused/early、入队剩余、base limit；100–250ms时间由现有逻辑TX owner注入，真实scope变化重新baseline。served是逻辑工作出队，不是唯一 DATA/Origin交付。owner parser-valid Middle DATA work packets/bytes作为独立Option，缺失/回退不得伪造零。age下限、端点采样peak均非精确每包时间/窗口全峰。源阶段FEC/physical loss需独立证据，后续report v2或独立测量，不用下游吞吐强行推断。
2. Wire：现行 TLS feature3/7和私有handoff严格匹配，WBC4未知TLV拒绝，Game严格拒绝LegacyQuality；不能向旧peer盲发新flag/Quality。现有AEAD/replay唯一的LegacyHealth固定10字节保持，另允许0–64字节opaque suffix；正式扩展 `WBDPRSR1` version/type/length + caller随机128bit challenge，HELLO28、ECHO/CONFIRM44、REPORT64。双方实际正M4完成确认互证且同已认证logical owner才激活；旧peer无回声，有限原Health机会后回原路径；无认证/不匹配/未知/格式错误/重放/旧scope/序号回退不影响原健康语义。Game每逻辑组共享报告单调序号，不按lane放大。报告累计工作/可选真实DATA处理bytes、sample interval、depth/cap/refused、observed peak、age lower bound & demand；包丢序号gap不能用上次累计差除以本次短sample。新报告发送due独立于原15s Health计时：活跃高压立即下一个既有control turn或约100–250ms；传输不可省去RTT，绝不假装即时控制、不设逐包ACK。不以压力字段单独刷新健康/退休/认证。
3. Sender controller：一会话一方向，已协商新鲜report、实际sender demand及持续真实共享压力时学习成熟服务率，使用本机actual copied first/credit use，非本机driver回收或presentation ACK。稳健多样本、初始cap相对已有实际成熟率、防孤立低谷，pressure持续且实际饱和才轻降，反馈无效试探回撤；低压慢探测。单一现有 Local→Middle/origin new-DATA relay ledger，manual优先、fresh peer cap优先、陈旧/未协商回H3303旧路径，不叠加两个独立限速器。ACK/SACK、重传、FEC修复、Health、UDP/ICMP仍原调度。旧peer不需要部署新软件即可继续工作。
4. Normal and Game scope：Normal authenticated control parse/emit已有hook，Game kind0 Health严格保持旧语义并独立解析typed suffix；旧owner/retiring/candidate不影响active逻辑预算。必须真实选择独立有效FEC源反馈/queue消费/peer freshness；不得用旧代残留更新新贷额。

## Prepared pure experiment only

- `v4_ingress_fair.rs` shared same-lock snapshot + `v4_peer_service.rs` pure receiver sampler，7 tests.
- `v4_peer_pressure_wire.rs` strict typed wire/negotiation，8 tests，test-only registration，无Health/transport接线。
- `v4_peer_service_controller.rs` isolated sender controller，9 tests，test-only registration，无实际ledger接线。
- 首次独立unit [52109802506](https://github.com/lly8666/wbd-next/actions/runs/52109802506) compile passed, 15/16 sampler/controller tests pass，unused真实业务低使用先误入no-response cooldown。已修正保留满载无响应回撤，业务未使用一整period且试探评估due优先正常解除，新增不误计no_response的断言；re-run [52110306815](https://github.com/lly8666/wbd-next/actions/runs/52110306815) 正式通过16个采样/控制器tests与8个wire tests。未接入产品或进行任何实际网络试验。独立准备源码commit `641c9501cdaa2753325bfa87b4c3ffa2b77c07fe` 及单测证据保留；后续R2隔离实际测试的产品树恢复H3303已选源码，三独立模块不在R2运行路径。
- 直接Linux-like本机调度对标R2为独立试验，保持2048物理环和H3303两臂0；若有效优先收口，随后再按证据决定是否加协议接线，不为协议而协议。

```feature-impact
{"kind":"none","ids":[],"reason":"H3304准备的是独立纯采样/编码/反馈控制模块与单元测试，尚未接入现有认证Health、控制调度、业务数据或生产发送额度；未改变生效功能。"}
```
