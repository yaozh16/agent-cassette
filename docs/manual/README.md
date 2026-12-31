# 使用帮助

<!-- 本目录的 Markdown 同时作为项目使用文档与 Web 静态帮助源文件。首页按用户任务组织入口。 -->

Agent Cassette 可以录制真实请求，再用保存的结果重复回放。选择要录制的请求类型开始。

## 开始录制

### 录制 LLM 请求

保存发给模型的请求、模型响应和响应时间。配置真实模型上游后，将客户端的模型请求地址改为录制地址。

[开始录制 LLM 请求 →](guides/record-replay.zh.md)

### 录制工具请求（E2B）

保存 Agent 对 E2B 沙箱执行的操作及其响应。准备真实沙箱，创建录制会话，再让工具请求经过会话端点。操作结束后关闭会话，保存完整记录。

[开始录制 E2B 工具请求 →](guides/tool-recording.zh.md)

LLM 响应中的工具调用描述与实际工具执行是两条链路。要同时保存模型交互和工具执行结果，需要分别接入这两个录制入口。

还没有启动服务？先按[快速开始](quickstart.zh.md)完成配置和启动。

## 使用录制结果

- [回放 LLM 请求](guides/record-replay.zh.md#3-回放)：发送相同请求，读取已保存的模型响应。
- [回放工具请求](guides/tool-recording.zh.md#5-回放相同请求)：创建回放会话，读取已保存的工具响应。
- [迁移到离线环境](guides/replay-migration.zh.md)：把录制数据带到另一台机器使用。
- [调整延迟与注入故障](guides/shaping-faults.zh.md)：测试 Agent 在慢响应、断连和错误情况下的表现。

## 配置与排查

- [使用管理界面](guides/web-config.zh.md)：配置上游与服务组，查看剧本。
- [查看请求轨迹](guides/observability.zh.md)：通过遥测定位请求和回放问题。
- [排查常见问题](troubleshooting.zh.md)：按症状查找原因和处理方法。
- [部署服务](guides/deployment.zh.md)：配置监听地址、TLS 和后台运行。
- [设置限流与计费](guides/governance.zh.md)：限制请求速率并查看用量。

## 参考资料

- [核心概念](concepts.zh.md)
- [配置项说明](configuration.zh.md)
- [API 参考](api.zh.md)
