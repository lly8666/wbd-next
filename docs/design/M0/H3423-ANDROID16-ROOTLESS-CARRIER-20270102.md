# H3423 Android 16 Rootless 虚拟网络 Carrier 完整适配方案（设计，待分阶段验证）

日期：2027-01-02。生产基线：`experiment/h3400-xor-obfs-simd` f331a891593953a43bf372c6ae3057174a416f69；H3417/H3418/H3419 仅独立诊断实验。本文件不是产品实现、性能结论或协议变更。

## 1. 决策和证据

目标：未 Root Android 本机 VPN；保留现有真实 TLS1.3 冷链、TCPlike/TLSlike 原有记录/传输语义、外层独立数据包交付特性、认证/完整性和 Rust 数据面；原 Root、Linux、Windows 及服务端保持不变。

已验证：
- H3417 Actions 53312755018：Google Play Android 13/15/16 user/release-keys、真实 Shell UID2000，CapEff/CapPrm=0。三个版本可创建并清理系统 TestNetworkManager TAP。仅 Android16 的被测镜像具有 TETHERING_VIRTUAL。
- H3418 Actions 53314903879：正常 release APK、官方 Shizuku 13.6.0、真实用户授权；Android16 通过创建 TAP、系统虚拟联网 STARTED、匹配 DHCP Offer、清理；Android15 只有 TAP。
- 用户 Android16 量产荣耀设备报告同一正向结果，已确认不是仅 AVD 行为；首次存在现有网络共享时正确停止，关闭后实际成功。
- H3420 初轮 Actions 53317924528及加强版53318284522：Android16 Shell UID2000、CapEff/CapPrm=0，独立 TAP DHCP DORA 获取实际租约、网关 ARP；系统选用 wlan0 默认上游，向 runner 自有 10.0.2.2:34320 UDP endpoint 的三个独立 nonce 由 runner 侧逐个接收并应答，TAP 侧逐个匹配；临时 TAP 删除。这是实际 AVD 上游双向传输证据，非仅 DHCP；加强版确认普通 UDP 对照、系统默认 Network100 与 Tethering 上游回调一致、停止共享状态后关 FD，清理正常；真实手机上游仍待验证。H3421 Actions 53318158982 已证明 Shell创建的 TAP经正常 Shizuku AIDL 传给真实普通 App UID/SELinux 域后，App 自身 fd直接发送 DHCP并收到匹配 Offer、关闭及清理；Shell 不代读写，从而确认首选 App native 数据面架构的关键 FD 前提。逆向 App VpnService TUN→Shell 在真实用户 VPN consent 后，通过匹配自有 UDP nonce 及 FD/接口完整清理（Actions53318924777）复验，进一步证明 L2/L3 设备描述符跨域能力，但产品仍优先 App owner。H3422 Actions53318866709：普通非debug App UID10217/untrusted_app/CapEff=CapPrm=0直接从 APK 加载 Go c-shared/Rust cdylib/JNI，无 exec；三次启停/12次双向pipe逐字节正确、idle Stop最大2ms、FD EOF；ARM64/x86_64双构建与16KiB静态对齐通过。H3425 Actions53319249503：新通用 Rust owned TAP I/O 模块真实隔离 Linux TAP + UID65534/Capabilities全0 actor，普通UDP三帧、超预算帧、EAGAIN/Stop通过，Android双架构rlib codegen通过；Android实际TUNGETIFF/fcntl与上述 App FD 交付合并验证随后完成。并行业务 VPN与外层上游、WBD 现有协议、HOL 与产品性能仍是单独决策关口。
- H3421 最终 Actions53319474842：普通 UID10218/untrusted_app 中实际 JNI ioctl `TUNGETIFF` flags=0x1002，原FD的 `O_NONBLOCK` 可正常读写设置并恢复；App直接匹配DHCP而Shell不代读写；App→Shell TUN普通用户授权反向传递及回收也通过。H3422B Actions53319746623：原项目真实 Go overlay、Rust engine 在 Android16 Google Play user/release-keys 普通 UID10217 实际装载，原Go Root入口仅作只读函数标识、未调用；ARM64/x86_64构建及六个ELF/ZIP 16KiB静态检查通过。H3426 Actions53319843529：原 H3425 Rust OwnedVirtualTap 直接消费真实普通 App 中授权TAP FD，完整发送342B DHCP Discover，读10个完整IPv4 Ethernet帧、匹配352B OFFER、malformed=0，显式Stop与接口移除通过；ARM64/x86_64编译链接，x86_64实机AVD运行。H3420 并存第三轮53319953138：普通 App VPN Network101 与 virtual TAP/wlan0 Network100 对同一自有 endpoint 10.0.2.2:34320 内层120/120、外层3/3，重叠窗口至少5次内层回环，互串token=0；虚拟TAP清理成功。该轮 Actions 总状态 failure，末尾VPN Stop日志缺失，第四轮继续专项修复，不将其称完整整轮验收。以上均不等于真实WBD协议连接。H3427 Actions53320822929（SOURCE19429ebd）：真实普通App UID10218/untrusted_app的原生Rust VirtualLan完整DORA，guest172.22.204.89/24、gateway172.22.204.183、lease3600s，ARP成功，普通App Java UDP对照，Rust writev明确接受4个IPv4 datagram，私有runner独立nonce echo 3/3（各74B IP datagram），Rust FD关闭与系统TAP清除通过；Linux单元测试156 pass，ARM64/x86_64 JNI链接，x86_64实际AVD。H3427只有初始IPv4 lease，无renewal/IPv6/真实手机公网/原WBD。H3420第四轮53320504257重复并存数据面正向，末尾普通stopService/stopSelf不能关闭系统持有TUN，按官方VpnService.Builder.establish合同显式关闭本App唯一PFD并验证接口删除。第五轮53321109660（证据3f63294e）完整成功：真实普通App UID10217 VPN Network101/tun0，scope自有包+10.0.2.2/32，内层49/49（主动Stop较早），外层UID2000/Cap=0 testtap0 DORA10.66.137.104/24、网关10.66.137.27 ARP，物理wlan0 Network100，真实独立runner3/3，重叠窗口5次内层回环、交叉截获0；先确认共享已停后关TAP，App主动关闭唯一establish PFD后VPN_CLOSED、tun0和Network101移除，物理100保持。另标准CTS合成独立上游TUN Actions53318722340也有真实3/3 NAT后UDP双向及清理证据。H3420为scoped VPN并存，不等于整机IPv4；H3432 Actions53321996987（证据17b2150b）隔离stock Android16全设备IPv4 VPN实测通过：系统0.0.0.0/0→tun0/Network101、Uids:<{0-99999}>、UnderlyingNetworks:[100]；不同普通App UID10217/10218均为真实独立56/56、51/51 nonce echo，普通Shell socket控制未抵达runner；系统virtual testtap0 DORA/ARP、actual wlan0 Network100、私有runner3/3，重叠窗口两个App各5次回环、互串0，TAP/tun0/VPN101移除、物理100保留。仅记录自有测试，不记录/转发其他App背景流量。仍未验证真实WBD/物理手机/公网/IPv6。

普通 TCP socket 或多 TCP 连接不能保留原外层独立交付；UDP/QUIC DATAGRAM 可解决其自身的有序流限制，但不能保持用户的现有外层协议。它们不作为当前替代方案。

## 2. 推荐的生产数据流

```
Android app / OS network stack
       | user-consented VpnService inner TUN (authenticated WBD /32)
       v
existing Rust Local/Middle TCP(BBR), UDP/ICMP, QoS, FEC, Game, record owner
       | existing original L3 carrier packet boundary
       v
new Android virtual-link owner (single TAP device / packet IO)
       | Android system-managed virtual downstream + routing/NAT
       v
actual Wi-Fi or cellular uplink -> existing unchanged WBD server
```

Shizuku：仅负责实际 UID2000 下的虚拟网络建立、绑定归属、系统回调与关闭；不参与稳态逐包通信。业务 VPN TUN 与外层虚拟 TAP 是两套不同接口、地址与所有权；外层 guest 地址由系统虚拟网络分配，不能和服务器验证后的 WBD inner lease 混用。

首选 native Go/Rust 运行在普通 App UID；H3421 已在真实 Android16 user AVD 证明经授权 Binder 传递的 TAP FD 能被该 App SELinux 域实际读写。它保留 App 对 VpnService 和私有配置的所有权。App 内加载只读 APK native libs；Go c-shared 启停接口加 Rust cdylib，JNI 只参与启动/停止/冷控制。当前 Root executable 依赖 Root 和 App 私有目录执行流程，不能直接删除 UID0 校验来当 Rootless 客户端。

若 App 不能合法使用 Shell TAP FD，而反向的用户同意 VpnService TUN FD 能合法传给 Shell，可评估在已经授权的 Shizuku UserService 中加载 native libs。保留 App 作为 VpnService 控制者；不把账号密钥写到共享目录。若两种 FD 路径均不成立，停止该架构，不改 SELinux/hidden API policy 或系统权限。H3421 已支持首选，逆向路径仅作为独立边界证据；H3422 原生 ABI 实验决定加载方案。

## 3. 唯一重要的新结构：共享外层 packet owner

现有 Android Root 外层 RX 为独立 AF_PACKET sockets，Go 冷链与 Rust M4 稳态当前有各自接收器。TAP FD 不同，复制同一 FD 不产生包副本，多个直接读者会竞争消费一个帧。不能照搬原模式。

新 virtual-link owner 是单个 TAP 的资源/包归属所有者，生命周期覆盖冷链及当前代际。这里的单 reader/writer 是所有权约束，不强制另起一个 CPU 线程；首个 Normal 单 lane 可保持现有 RX/TX worker 分工，只允许一个持有明确 RX 权限的 reader 和一个 TX 提交者。可以合法地为读、写各持有同一文件描述的专属引用，但绝不允许两个 reader 竞争 TAP 队列。多 lane/代际时再在同一 RX owner 内做真实 tuple demux，不提前为全部模式新增常态队列。它管理正常的 Ethernet/L3 边界和 guest 网络状态。Go 原 ColdRawEndpoint 使用局部冷控制通道读取/提交原有数据；在完成真实 TLS 和受保护的原有 detach/commit 后，后续 packet ownership 交给同一 Rust M4，原有业务 inner TUN、会话密钥、PN、FEC 等不再复制到 Go。使用现有已验证的 Go 冷链结果绑定新 carrier，不允许 native 自行推断序列状态。需要为最终冷控制包和已接管业务数据建立明确、原子的归属边界；多代际/多 lane 的 tuple demux 归属于一个外层 reader，不能用多个 fd 消费者竞争处理。Go 只处理冷控制，不加入热路径。

H3428 源码核对与实验表明，唯一RX交接不只是 Detach 后与 Rust loop 的竞态。现有服务端在最后 protected reply `writeFull` 收到真实累计ACK后即可 `DetachTransition→prepared.commit→finish(true)`，而客户端 `HandleSegment` 的 `BootstrapStream.Feed` 在本地真实TLS reply验证/ColdSnapshot/Detach之前就推进NextSeq和发送累计ACK。原物理raw RX在native启动前可继续消费；共享TAP若照搬，早到的稳态帧会被错误归属到bootstrap。Actions53321134854 -race真实原association确定反例 `expected_tls_end=204 actual_receive_boundary=208 early_bytes=4 old_duplicate_classified=true`，纯候选model `final_tls_boundary=208 native_early_unfed=true sender_ack/retry/piggyback_ack/out_of_order/duplicate/stop=true`，原四项测试通过，详见 H3428设计a2bcf586。候选仅在真实TLS握手验证后、最后protected request之前激活窄范围读需求边界；request实际ACK等待/纯ACK、piggyback、无连续进展乱序重复、TLS reader新需求必须按原语义发生，reply精确读完后无新的真实读需求才停在TAP队列，唯一RX经过明确同步交给Rust。保留原两次即时冻结final ACK与六次80–4480ms有限纯ACK guard；不是改变线协议，不猜TLS record type，也没有稳态Go数据pump。纯模型尚非真实uTLS验证；下一步原FakeTCP双方冷链+真实TLS fixture验证。H3431 Actions53321738059（SOURCE5b2a0d1d）在H3427上已通过真实Android16普通 UID10218 不可Clone RxAuthority、TxAuthority（唯一实际OwnedFd内部共享，无额外dup、每包无Binder/全局Mutex），真实批[echo1,非法IPv4,echo2] accepted_prefix=1/uncertain=None，cold readiness=true但不读，唯一一次cold→steady转移后steady正确读echo1、实际TX与steady poll时间区间重叠发送echo2，runner3/3、各只一次、同FD join+stop，TAP移除。ARM64/x86_64链接、Linux157单位测试；不代表真实WBD cold gate。H3433复用原 `ipv4_tcp::build_scatter_header<FrozenRecordHandle>`，L2+原L3/TCP头+原冻结payload三个iov单次writev，现有contiguous builder逐字节对照及原parse_data_packet_fast/parse_ack_packet/协商SACK参数，先隔离真实TAP. 保留物理raw metadata独立验，虚拟provenance来自真实LAN owner，不伪造AF_PACKET。Linux/Android Root及Windows服务端原入口保持不变。

具体源码边界（生产基线）：
- `r0/go_overlay/internal/faketcp/raw_detached_data_linux.go`：ColdRawEndpoint 合同；新增明确 virtual endpoint，保留既有 raw endpoint。
- `r0/go_overlay/internal/v4productcli/path_supervisor_linux.go`：openOriginalClientColdEndpoint、retireOriginalClientColdRX、代际切换。当前 Android IPv4 handoff 直接依赖 RawIPv4Endpoint；虚拟后端须有真实且独立的接收归属切换，不沿用 Root 专属分支。
- `r0/go_overlay/internal/v4productcli/linux.go`：Run 的 Android Root UID 检查和 runClient 的 Root RST/physical path。增加独立且明确的 Rootless 入口，而不放宽旧入口。
- `r0/go_overlay/internal/v4productcli/system_vpn_session_linux.go` 与 `RootDeviceVpnService.java`：现有开发版 system VPN 已演示“原 TLS 验证 lease/record budget→用户授权 OS VpnService→原 TUN FD→Rust”。现实现限制 Root、Normal、AUTO lease、verified TLS、无轮换；Rootless 首阶段复用并保持其真实租约/MTU顺序，不把该既有开发版误称已支持非Root或Game。
- `r0/go_overlay/internal/realityfront/bridge_v4_linux_client_product.go`：真正 EstablishClientV4、ColdSnapshot、assoc.Detach、bridge.prepareAuthenticatedClient、authenticated lease/TUN、carrier attach、loop start。保留这些提交步骤。仅新增 virtual carrier attach 与生命周期合同。
- `crates/wbd-engine/src/v4_embedded_go.rs` 及 `v4_game_public_kernel.rs`：当前 Entry/loop 紧耦合 ScopedRawIpv4Rx/Tx，故不是只替换一个 syscall。新 carrier 适配在 M4边界，原 protected owner、FEC、Middle/Local、QoS 不改变。可参考现有 Windows carrier 的 WinRx/WinTx enum 做最小实际后端分派，勿将 TAP 塞进伪造的 raw socket 状态。真实物理路径的 AF_XDP/socket credit、sndbuf/outq 指标与 TAP 的 read/write 结果应分别报告。
- `crates/wbd-platform/src/linux_raw_carrier.rs` 与 `linux_raw_rx_contract.rs`：现有物理 RX 验证真实 AF_PACKET metadata 和 exact tuple；新 TAP adapter 要明确使用真实 virtual-interface provenance，复用通用 L3/tuple/校验/认证逻辑，不伪造 AF_PACKET 元数据、不让虚拟路径削弱原始校验。

TX/RX 合同：按完整独立 IP 数据包处理；TAP 读写反馈只报告真实长度和确定完成的前缀。虚拟 TAP 是字符设备，不可假定 sendmmsg/recvmmsg 或 AF_XDP 批量总能使用。可采用既有 buffer/headroom 和单次每包提交，尽量避免额外复制与热路径 Binder；不声称具备物理 raw 基于批量 socket 的相同性能。

## 4. 路径、MTU、恢复

- 现有 Root 物理选择依赖实际系统接口、标记/route readback、Root RST 规则。Rootless 由 Android Tethering 管理外层转发，不调用 Root 工具或改写 host 路由/NAT。其现有 per-Network 原逻辑不能机械重用。
- 系统 Tethering 默认上游选择是独立约束。必须实测外层不回流至用户 VPN，核对实际 Wi-Fi/cellular upstream。在没有真实支持的情况下，不承诺每条 lane 分别选择不同物理网络或与其他 hotspot 共享并存。
- 内部 DNS/认证 bootstrap 用 OS 支持的选定 Network/DNS 引导能力，保持真实服务器校验。认证 lease 获得后才建立/启用业务 VpnService 路由。不得使用默认业务 VPN 本身作为自己的上游。
- 原 MTU/record limit 计算和保护不变。virtual TAP MTU、实际 upstream 能力和路径可观测 MTU 共同决定输入预算，使用现有保守规则；不能把虚拟 MTU直接当作外网 PMTU。
- 优先 IPv4 guest，IPv6 RA/prefix、仅 IPv6 蜂窝/CLAT 与 IPv6外层需要单独真实验证。
- 上游切换、guest 地址变化、Shizuku 服务关闭、用户 VPN撤销均属于 owner 事件；沿用现有 Health、冷重连、代际和 Stop 边界。一条外层虚拟 link 可以复用现有多个 tuple，直到系统撤销/地址变化；需要真实验证 NAT/conntrack 共享上游在网络切换时的行为，不能声称跨网自动连续。
- 初期明确不加入 Root 侧全局路由命令、iptables、系统设置操作、hotspot 路由接管。内层全应用/指定应用可按 Android VpnService 的公开路由能力逐步接入。DNS 和 CN-IP策略沿用现有语义，Root 专属功能不能默认承诺。

## 5. 实际开发与验收顺序

1. H3420：初轮已证明完整 DHCP lease 和实际 AVD 默认上游的受控 UDP 双向转发；完成清理与对照复测，再验证用户原物理设备。区分模拟 test network 与真实物理/默认网络。若系统转发明明可达但送包受 NAT/conntrack/链路语义限制，先收集事实再选择下一步，不能得到 DHCP Offer 就宣布 WBD 可用。
2. H3421 已证明实际 Shizuku 授权的 Shell→App FD transfer、App直接读写和正常 cleanup，因而选 App 原生所有者；H3422 App native Go/Rust ABI 在 Stock user AVD 已通过，完整产品库装载继续。另需确认真实 VPN业务 TUN 与外层 virtual TAP 同时工作时，上游仍为物理网络。
3. H3425 通用 OwnedVirtualTap adapter 已在独立真实 Linux TAP/无特权 actor 及 Android双架构编译完成初步验证；继续 Android实际 App FD ioctl核验已完成。下一步构建通用 virtual LAN DHCP DORA/ARP 与 IPv4 datagram收发边界（H3427），同时落实原 Go冷链与 Rust稳态单reader归属合同（H3428），不改 WBD 协议。最小 native 启停后，用原 Go ColdRawEndpoint 冷链连接现有 Linux 服务器，与既有真正 TLS1.3 验收 trace 一致。
4. Normal Off (原有认证记录) 实际双端 TCP/UDP/ICMP/租约/MTU/Stop，外层包观察与原有结构一致；丢包乱序下记录独立交付测试，证明后来的独立业务数据不因某个外层包未恢复而被额外有序字节流阻塞，明确区分内层 TCP 每流本来就存在的 HOL。
5. Normal Fixed6/Auto 复用现有 M4、FEC 修复与健康指标，先少量真实负载、再弱网满载，测真实 packet drop、CPU/GiB、P99、修复生成/到达，不以虚拟链路理论估计性能。
6. Game2/4 真实多 lane、轮换、重连、配置修复与所有权收尾。共享 TAP 使用单 reader 明确 demux，保持原有每组/每 lane 产品语义。不要把默认共同上游说成独立物理多路径。
7. APK 集成：先独立 Rootless 入口/GUI，再按实测扩展已有配置和设置。Root/Windows/Linux原路径回归，现有协议/服务器不变。

每一步保留独立证据与失败版本。只有同一个已冻结 source、同 runner 或同一真实设备、同工作负载可对比 CPU/吞吐。量产 user 设备非 Root 与 Root 对照不能随意跨 CPU/runner；可用同一 userdebug 测试系统对照性能，但不得把 userdebug 能力当量产权限验证。

## 6. Android 11–15 / EMUI 11

旧版系统的 Ethernet test-interface + tethering service 是独立候选，不要求存在 TETHERING_VIRTUAL。Android11–15正式 AOSP tag 的 EthernetServiceImpl 对测试接口与请求/释放接口允许已有 NETWORK_SETTINGS；但系统是否登记 Ethernet 服务依设备 feature，是否为自有 TAP 需设备实际回调确认。旧路径有全局测试接口开关和默认 Ethernet 候选选择，和 Android16 指定自有虚拟接口的模式不同。H3419 首轮 Google Play phone AVD API29/33/34/35 仅 TAP，无 Ethernet 服务；官方 TV user/dev-keys Android12/13/14 对照实际发现服务、权限获准、预约回调 eth0，因非自有 TAP 未开始 tethering。第二轮53318231789，Android11 Automotive user/release-keys及Android12/13/14 TV user/dev-keys 官方 -no-ethernet 硬件条件，真实自有 TAP 被选作 Ethernet server、type5启动、DHCP匹配、完整清理四组通过。服务存在取决于系统 device features；Android15 QPR1代码存在 type7但 `setVirtualMachineTethering(enable)`固定 `avf_tap_fixed`，不能选择自有TAP；QPR2/r32/r36正式 AOSP代码才提供可指定接口的 type7虚拟联网API，优先探针检测该路线，API35-ext14/ext15官方镜像53318957399实际 type7存在但 setInterfaceName 不可用；独立 API35 ps16k user/dev-keys 镜像53319353177则 type7不存在（三组安全补丁均2024-09-05）。SDK Extension、APEX版本号不等同QPR/运行时API，需具体验证而非版本号硬编码（旧版证据分支51aaeeb5）；不把隔离 CTS test API 当通用产品支持；不能抢占实际用户 Ethernet/热点。Android10 虽然有 TAP，缺少该 Ethernet tethering 流程；许多 EMUI11 是 Android10/API29。低层管理入口属于其它、全局影响较大的能力边界，不能直接替代官方系统共享管理，也不能以获得权限为由绕过产品策略。需按具体系统实测，Android10 不默认纳入产品承诺。Android10–13 NMS正式tag进一步比较：API29 forwarding/tether/NAT旧入口检查 CONNECTIVITY_INTERNAL，从API30起同方法改为 NetworkStack.checkNetworkStackPermission，仅接受 NETWORK_STACK或MAINLINE_NETWORK_STACK，Shell manifest两者均无；API35旧NMS路径还明确在V+不支持相关调用并迁至TetheringManager。原生INetd相关事务API29–35均检查NETWORK_STACK/MAINLINE_NETWORK_STACK。故无需Root的跨代一致层是TAP dataplane，不是统一低层物理转发控制面；不能把API29的旧代理用作后续版本的通用方案。H3430 Actions53321884491 5/5，统一普通release APK minSDK29 / source5ee922cc，API29/33实际Shizuku正常授权下只读库存，API36具名virtual真实TAP/DHCP通过；独立API34同步flag观测通过，尚不代表旧版产品。API29库存和跨代普通安装有效。Android11–13 EtherTracker dump filter会随test flag变化；Android14/15已改成固定 mIfaceMatch、独立flag且dump不输出。新同步 `getInterfaceList()`每次实际netd接口列表再 `isValidEthernetInterface` 过滤，可能用自有testtap及只读sentinel区分flag，需要隔离ON/OFF对照，RemoteException空列表可能使无sentinel实机的负向结果不唯一。不得把 unknown当OFF或预约别人的真实Ethernet端口。H3430 API34真实同一个testtap0存在时 OFF列表[eth0]、ON[eth0,testtap0]、恢复OFF[eth0]，eth0为只读sentinel从未预约/共享；内核前后列表一致但发现先OFF再关闭FD会残留EthernetNetworkFactory testtap记录。AOSP API34/35源码：RTM_DELLINK先经过isValidEthernetInterface，OFF会忽略testtap删除事件，而removeTestData仅清配置不untrack。实际正确顺序候选为stop/release自己的请求→flag仍ON时关FD、等待真实isAvailable=false/Tracker记录移除→恢复原flag；H3430 cleanup Actions53322526628独立两路径均通过：flag观测路径关闭FD时ON、tracked before=true、after=false、最终OFF/eth0原状态；legacy type5真实own TAP START/DHCP Offer、stop/untether/release、FD close时ON并确认tracked=false、最终OFF；前后filter/owner/mode/requests一致且无tracker残留，旧失败保留。随后H3435验证legacy type5默认wlan0真实私有UDP上游，不把旧局部DHCP作完整转发。Android10 AOSP Shell manifest 具有 CONNECTIVITY_INTERNAL，实际 API29 AVD授权也为真，因此H3424 Actions53318958362实际 network_management Binder可达，转发/共享状态/共享接口列表和自有TAP interface config读取成功；前后 forwarding=false、sharing=false、列表空，TAP清理。没有启用全局转发/NAT、不更改现有网络服务所有权，查询通过不等同产品合法可用。

## 7. Shizuku 依赖、开机与会话生命周期

Shizuku不是数据面依赖，授权系统控制主体才是依赖。Android10–16 首个正式 AOSP release tag 的 Manifest 均为 `MANAGE_TEST_NETWORKS=signature`、`NETWORK_SETTINGS=signature`、`TETHER_PRIVILEGED=signature|privileged`；不是普通安装/运行时权限或 Device Owner 可以授予的纯 signature 权限。Android15起非系统平台签名应用也涉及厂商系统签名权限白名单。来源：[AOSP Android16 Manifest](https://android.googlesource.com/platform/frameworks/base/+/refs/tags/android-16.0.0_r1/core/res/AndroidManifest.xml)、[DPM API](https://developer.android.com/reference/android/app/admin/DevicePolicyManager#setPermissionGrantState(android.content.ComponentName,java.lang.String,java.lang.String,int))、[签名权限白名单](https://source.android.com/docs/core/permissions/signature-permission-allowlist)。

优先复用官方 Shizuku，首次无线调试配对/应用授权/系统VPN授权，日常在App内正常连断/重连；没有每包Binder开销。手机系统重启会终止原Shell进程，官方非Root Shizuku手册明确每次重启需重新启动；配对身份可能保留但不等于服务已运行。Android11–16 AOSP AdbService保存无线调试状态，信任网络/授权有效性和OEM实际行为决定能否重新连接，Android10及以下官方非Root启动通常需要电脑ADB。允许用户自行选择经正常授权的ADB控制组件，但它不能成为跨所有设备永久提权，也不值得为性能重复造Shizuku。OEM正式系统集成是另一路径；标准 VpnService Always-on 可实现普通App跨重启恢复，不过不能直接替代此架构的外层虚拟链路或现有无额外有序流HOL的报文路径。来源：[Shizuku手册](https://shizuku.rikka.app/zh-hans/guide/setup/)、[Android16 AdbService](https://github.com/aosp-mirror/platform_frameworks_base/blob/android-16.0.0_r1/services/core/java/com/android/server/adb/AdbService.java)、[Android16 AdbDebuggingManager](https://github.com/aosp-mirror/platform_frameworks_base/blob/android-16.0.0_r1/services/core/java/com/android/server/adb/AdbDebuggingManager.java)、[VpnService](https://developer.android.com/reference/android/net/VpnService)。

已有 H3421/H3426 证明普通App持有可直接收发的TAP FD，但不是证明 Shizuku服务关停后系统共享必然清理或数据面始终继续。AOSP virtual tethering全局配置及显式启停与TAP FD引用寿命是不同状态；H3429 Actions53322064609（证据21db3b21）三个独立 stock AVD 场景全通过：正常App Stop显式双方FD和tether stop后约2s TAP/服务消失；App force-stop后第一快照 App/Shell UserService/TAP/TetheredState均消失、重复五次；官方Shizuku Stop使Binder/Shell进程已死但App PID/所持FD/TAP/tether短暂仍在，TUNGETIFF真实0x1002且限定一次本地DHCP仍PASS，App随后关自身FD，远端显式清理返回DeadObjectException，约2s后TAP/共享均清除。原旧fixture总verdict因远端清理ACK缺失为NOT_PASSED，不代表DHCP失败。证明三个生命周期不同；没有验证授权撤销后、真机OEM或跨重启的持续性。不以Binder death代替明确的会话Stop，不尝试恢复用户已撤销的授权。现实可交付目标：一次配置，日常一键连接，手机重启后按系统正常规则恢复一次控制面。

## 8. 进入实质WBD接入前并行门槛

- H3428B：真实原FakeTCP双端/uTLS/原EstablishClientV4与ServerV4的 opt-in read-demand gate 已通过 Actions53322690307；扩展同源 A/B -race -count=10 Actions53322979711/source1ecd57df，40/40真实server commit/双端认证ColdSnapshot/冻结ACK/Stop。旧逻辑健康10/10、弱网10/10错误推进26B且early保留0/20；候选健康10/10、弱网10/10推进0B且exactly one early frame保留20/20；弱网两臂20/20实际reply拆分乱序+RTO；armed cancel 10/10 join且server无commit；无race/失败。artifact18475158819。真实TLS，本地wire fixture、非Rust M4或实际Android；早轮失败为staging旧donor test companion/MSS初始化。H3437直接复用旧Go `MarshalSegment`, `ParseIPv4TCP`, `ParseOuterTCP`，在真实唯一ColdRx/TxAuthority基础接实际虚拟endpoint，先隔离Linux真实TAP+原TLS fixture，再实际stock Android→明确私有Linux peer；冷期最小FFI、热路径无Go。
- H3433：原IPv4/TCP builder/parser与授权TAP的scatter/真实提交结果，原冻结记录字节不变，独立用于后续M4。H3434：复用原Android Actions宿主侧 `-wifi-tap`→私有bridge/netns Linux peer，不使用guest root，验实际virtual TAP→系统物理wlan0→真实host TAP IPv4 UDP与私有peer。既有10.0.2.2 host alias UDP可达不能直接证明用户态emulator网络能够透明传递原WBD独立TCP-like报文。
- H3436：真实普通App先取得用户VPN同意，实际Go native typed `AcquireAuthenticatedTun(ctx, lease, peerMSS, clientLimit, serverLimit) -> (*os.File,string,error)` via JNI/Java 的回调、真实TUN FD归属、状态readback、Stop/cancel，纯fixture gate而不是伪造WBD auth。复用现有真实租约后TUN创建顺序；不调用旧Root入口。待上述接口门槛通过后，以真正原WBD Normal Off 双端 TLS/M4 内核传输为下一主要验收，不再用UDP平台实验替代产品。