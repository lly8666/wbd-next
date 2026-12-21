# H3101 完整兼容层的对照

```feature-impact
{"kind":"none","ids":[],"reason":"Qualify the frozen H3101 product with platform forwarding ownership, early vs. live sharing, real TCP/UDP/DNS and precise scoped rollback."}
```

不再让用户逐个设置试错。Linux 以真实业务比较已有前置转发终止链、
自动 scoped 私链、恢复以及中途注入批处理失败后的原共享。Android
使用同一冻结产品，验证已经开 Wi-Fi 时前置准备早于原生入口、后开的
USB 会话不重启原载体，以及自动／手选、DNS 与 IPv4 数据回归。这些
是隔离内核测试，不声称是物理 Wi-Fi 或特定厂商手机的通过。

第一轮真实 Linux 已通过自有链正常转发、旧链未改动、NAT 批事务失败
时的精确撤销与原共享，以及具名转发的独立保留/释放。
Android 首轮的编译错误位于前置工作目录创建的变量声明，已改为局部声明；
修正未触及任何策略/数据路径。重跑绑定新精确源和自己的 APK 构建。

第二轮冻结的双 ABI 构建、真实 Linux 和受控 Android 16 均通过。
追加桥成员单测覆盖只暂停共享桥及其证实的一个成员、保留无关 AOSP
同类程序，再恢复精确原状；这是控制层单测，不冒充厂商驱动实测。
