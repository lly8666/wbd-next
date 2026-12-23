# H3128: Linux CLI 配置测试夹具补全

```feature-impact
{"kind":"none","ids":[],"reason":"Complete the test fixture's required local port and rerun the same configuration CI; production behavior is unchanged."}
```

[首轮 CI](https://github.com/lly8666/wbd-next/actions/runs/51277544887) 的 Android 生产 Java 编译、配置往返和纯 Go 地址规则已经通过。Linux 命令行用例的基线参数少了必填 `--local-port`，被原有解析器拒绝，未到用于验证租约保护的断言。只补全夹具参数和测试触发范围，不改生产代码；再次验证两端。
