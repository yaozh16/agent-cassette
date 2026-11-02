# 使用手册

AgentCassette（`agent-cassette`）的使用文档，面向**使用者**：测试工程师、集成工程师与运维。设计意图、内部结构与编码约定请见 [docs/architecture](../architecture/01-project_target.zh.md)，两者互补、不重复。

## 读者分流

| 你想做什么 | 从哪读起 |
|---|---|
| 第一次接触，先跑起来 | [快速开始](quickstart.zh.md) |
| 理解三档模式 / 剧本 / 整形 / 故障等概念 | [核心概念](concepts.zh.md) |
| 调整配置、接入 Provider | [配置参考](configuration.zh.md) |
| 对接 API、解析遥测、手写剧本 | [API 参考](api.zh.md) |
| 完成某个具体任务 | [操作指南](guides/README.md) |
| 遇到问题 | [故障排查](troubleshooting.zh.md) |

## 文档地图

| 文档 | 职责（回答什么） |
|---|---|
| quickstart.zh.md | 5 分钟内怎么跑起来并看到录制 → 回放闭环 |
| concepts.zh.md | 模式、剧本、匹配、整形、故障、治理、遥测的心智模型 |
| configuration.zh.md | 每个配置项的含义 / 默认值 / 示例 |
| api.zh.md | 端点、运行策略、剧本文件格式、遥测事件格式 |
| guides/ | 录制回放、回放迁移、整形故障、治理、观测、Web 配置、部署七类任务的手把手指南 |
| troubleshooting.zh.md | 常见症状 → 原因 → 解法 |

## 阅读路径

- 测试工程师：quickstart → concepts → guides/record-replay → guides/shaping-faults
- 集成 / 平台工程师：quickstart → configuration → api
- 运维：quickstart → guides/deployment → troubleshooting
- 贡献者：先读 `docs/architecture/` 全量，manual 仅作为使用视角补充

## 当前版本说明

版本 `0.1.1`。已实现统一端点（forward / record / replay / mixed）、运行时 Upstream 管理与真实连接测试、确定性回放、三档整形、故障注入、限流计费、遥测与校准；鉴权与多账号治理仍为初版简化形态，详见 [concepts.zh.md](concepts.zh.md#治理) 与 [05-roadmap](../architecture/05-roadmap.zh.md)。
