# RouterOS x86 标准 Socket 带宽测量镜像

此镜像是普通 iperf3 带宽测试服务，不是 WBD，不包含原始报文发送、隧道或外层流量伪装；由你控制的受授权测试网络测真实 RouterOS 容器的 TCP/UDP 基础处理能力。它只接受一次测试，最长90秒自动结束，不在设备开机时启动。

## 文件

- ROS-x86-standard-network-test.tar：Docker 格式 x86_64 容器镜像。
- SHA256SUMS：校验镜像文件。
- image-manifest.json 与 runtime-version.txt：镜像及软件版本记录。

## 导入

在 RouterOS 自有设备上，选择已有专用容器测试网段与 VETH（仅允许你的测试客户端访问，不开放公网通用入口）。请先检查地址无冲突，测试过程不会改动原有 RouterOS 防火墙或全局参数。

上传 tar 文件，按设备的真实文件路径替换下面占位符。独立 root-dir 不与其他容器共用。保留设备原有访问控制。

```text
/container/add name=socket-bandwidth-test file=ROS-x86-standard-network-test.tar interface=<已有专用测试VETH> root-dir=<独立测试目录> logging=yes start-on-boot=no
/container/print detail
/container/start [find where name="socket-bandwidth-test"]
```

从你控制的可信测试客户端运行官方 iperf3。每次测试前启动上述容器，测试结束会自行退出。使用实际容器私有地址替换占位符。

```text
iperf3 -c <测试容器IP> -t 10
iperf3 -c <测试容器IP> -R -t 10
iperf3 -c <测试容器IP> -P 4 -t 10
iperf3 -c <测试容器IP> -u -b 10M -t 10
```

前三项分别是单流上行、单流反向、4条并发 TCP；最后是受控的10Mbps UDP 初始测试。逐次执行，不要在非维护时间冲击生产网络。检查设备 CPU、容器状态和日志，与实际测试客户端输出对应。

```text
/system/resource/print
/container/print detail
/log/print where topics~"container"
```

此结果仅衡量普通触用 Socket 的基础路径；不能替代 WBD 的 FEC、RAW 或实际隧道业务成绩。不要向未授权设备或第三方公网地址运行带宽测试。

官方参考：[iperf3 使用手册](https://software.es.net/iperf/invoking.html) · [RouterOS Container](https://manual.mikrotik.com/docs/containers/).
