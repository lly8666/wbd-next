# H3095 Android 热点与 USB、托管 DNS 共存和后台常驻

```feature-impact
{"kind":"updated","ids":["android-root-client","android-root-tether"],"reason":"Keep the device and tether DNS owners on separate sockets, reconcile active Wi-Fi/USB downstreams in the Root system scope, and let the user retain the foreground tunnel after removing the app task."}
```

诊断 (27) 到达租约读回和 APP_FAMILY_READY，UID_APPLY 两次失败，
未观察到 SYSTEM_TUN_READY。AOSP 的共享 DNS 服务与旧 WBD 都绑定 53，
独立网络命名空间复现了两种启停顺序的监听冲突；诊断未包含手机上实际
EADDRINUSE，不把机制试验冒充真机证据。

明文 DNS 连接改为独立端口，保持原查询目标及回包来源和端口，不能用
IPv6 NAT 作为通用前提；只使用用户选择的 IPv4 DNS 路径，保留 AAAA
空答、外层 IPv6、外层 TCP/53 以及连接前服务器启动解析的原约束。

后台常驻开关只保留用户已经启动的前台 Root 会话。通知里的 STOP 不改变；
不会自动改电池或开机权限，不会在系统强制停止后偷偷重连。

开发验证独立报告，模拟器和 Linux fixture 不替代实机 Wi-Fi/USB、
OEM 硬件/BPF 转发及后台省电设置的证据。

托管验收分别执行 stock Android 既有 DNS（带独立模拟平台 53 监听）、
Linux 两下游真实转发和设置保存，不用 UI 检查代替实体热点/USB。

源码移植保留老版已核实的 tether ingress 识别和原状恢复；不改写 BPF 程序或 map。
已有物理 HAL 仍运行或无法核实时，本机隧道正常，界面单独说明共享未接管。
