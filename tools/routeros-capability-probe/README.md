# ROS H3371 x86 实体环境能力检查镜像

这是单用途诊断镜像，不是 WBD 服务端。无端口监听、不经过公网、不发送网络包、不创建 TUN 或修改任何防火墙/路由。用于核对 RouterOS 7.21.5 所在真实设备与已验证 CHR 7.24.7 的内核、架构、标准 Socket、AF_XDP socket 及 TUN 设备打开能力差异。

## 文件和操作

1. 解压 Action artifact，校验 `SHA256SUMS` 里的 `ROS-x86-capability-probe.tar`。
2. 上传该 tar 到你自己的 RouterOS 文件系统。
3. 为这次诊断创建一个新的、未接入 LAN/WAN bridge 的 VETH。以下 IP 仅是示例；先确认与你已有地址无冲突。诊断不需要网关、路由、DNS 或 NAT。

```text
/interface/veth/add name=veth-wbd-cap address=172.31.250.2/30
/container/add name=wbd-cap file=ROS-x86-capability-probe.tar interface=veth-wbd-cap root-dir=wbd-cap-diagnostic logging=yes start-on-boot=no
/container/print detail
```

如文件是上传到外置磁盘，按 RouterOS Files 中真实路径修改 file 和 root-dir，勿使用现有容器根目录。等待镜像解包完成，然后仅启动本次新建实例。

```text
/container/start [find where name="wbd-cap"]
/log/print where topics~"container"
```

镜像会输出 `ROS_CAP` 一系列行，并自行退出。请回传这些行，不需要管理账号、密码、密钥或完整配置。最后一行应是 `ROS_CAP DONE`。检查结束后可按 RouterOS 标准容器管理流程只删除本次诊断实例及独立 VETH；不动原有网络。

注意：`AF_XDP_SOCKET PASS` 仅证明能创建该地址族 socket，不等于接口绑定、驱动或生产性能已通过。TUN 设备打开也不代表完整业务。该镜像未安装任何隧道服务，不代表 WBD 公网兼容发行。

参考：[RouterOS Container](https://manual.mikrotik.com/docs/containers/) · [VETH](https://manual.mikrotik.com/docs/containers/veth/).
