# 配置参考

<!--
由 agent-cassette gen-config 从配置 schema 自动生成，请修改 schema 后重新生成。
-->

## operation_directory

> instance-scoped base directory for relative runtime paths

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `operation_directory.root` | `string` | `"."` |  |

## gateway

> unified gateway: HTTP/HTTPS listening, protocol parsing, auth/rate-limit, mode routing

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `gateway.auth.enabled` | `boolean` | `false` |  |
| `gateway.control` | `object` | `{}` | 接入控制面参数（当前无配置项）。 |
| `gateway.protocol` | `object` | `{}` | 协议适配参数（当前无配置项）：当前仅 OpenAI chat completions。 |
| `gateway.router.default_mode` | `string` | `"replay"` |  |
| `gateway.router.mode_enable` | `object` | `{"forward":true,"mixed":true,"record":true,"replay":true,"replay-proxy":true}` | 各模式启用开关；未列出的模式视为禁用，字段整体缺省 = 全部启用。 |
| `gateway.telemetry` | `object` | `{}` | 接入打点参数（当前无配置项）。 |
| `gateway.transport.listen_addr` | `string` | `"127.0.0.1:8080"` |  |
| `gateway.transport.tls_cert` | `object` | `-` | 可选：TLS 证书路径（与 tls_key 同时给出时启用 HTTPS）。 |
| `gateway.transport.tls_key` | `object` | `-` | 可选：TLS 私钥路径。 |

## proxy

> real forward service: upstream-backed provider adapters, governance, trajectory, probe timing

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `proxy.account` | `object` | `{}` | 账号池参数（当前无配置项）：当前为单账号直连。 |
| `proxy.forward.recording` | `boolean` | `false` |  |
| `proxy.governance.burst` | `integer` | `20` |  |
| `proxy.governance.enabled` | `boolean` | `false` |  |
| `proxy.governance.rate_per_sec` | `integer` | `10` |  |
| `proxy.provider.api_base` | `string` | `-` | 首启候选的 Provider API 基础 URL。 |
| `proxy.provider.api_key_env` | `string` | `-` | 首启候选的凭据环境变量名；只保存引用，不保存 Key。 |
| `proxy.provider.model` | `string` | `-` | 首启注册前必须在真实模型目录中存在的默认模型。 |
| `proxy.provider.provider` | `string` | `-` | 首启候选的显示名称；不用于猜测协议或模型。 |
| `proxy.telemetry` | `object` | `{}` | 转发打点参数（当前无配置项）。 |
| `proxy.trajectory` | `object` | `{}` | 轨迹观测参数（当前无配置项）。 |

## recorder

> recording and script production: session capture, script build, tool trim, format, versioning

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `recorder.builder` | `object` | `{}` | 剧本构建参数（当前无配置项）。 |
| `recorder.format.provider` | `string` | `"openai"` |  |
| `recorder.hook.execution.cli.allowed_programs` | `array` | `[]` |  |
| `recorder.hook.execution.cli.enabled` | `boolean` | `true` |  |
| `recorder.hook.execution.cli.timeout_ms` | `integer` | `30000` |  |
| `recorder.hook.store.path` | `string` | `"data/hook-plans.json"` |  |
| `recorder.session.retain_request_raw` | `boolean` | `false` | 是否在剧本 meta 中保留原始 LLM 请求，默认关闭。 |
| `recorder.actrail.enabled` | `boolean` | `false` | 录制成功后是否把原始请求直推 actrail-kv receiver。 |
| `recorder.actrail.receiver_url` | `string` | `""` | actrail-kv-receiver base URL；启用时必须填写。 |
| `recorder.actrail.endpoint_key` | `string` | `"llm-primary"` | 写入 `X-Actrail-Endpoint-Key` 的逻辑路由标识。 |
| `recorder.actrail.agent_key` | `string` | `-` | 可选 `X-Actrail-Agent-Key`。 |
| `recorder.actrail.model_deployment_key` | `string` | `-` | 可选 `X-Actrail-Model-Deployment-Key`。 |
| `recorder.actrail.session_source` | `string` | `"none"` | 会话来源：`none`=不发；`recorder`=发送录制 session id（客户端 `x-session-id` 优先）为 `X-Actrail-Session-Key`。 |
| `recorder.actrail.source` | `string` | `"agent-cassette"` | 写入 `X-Actrail-Source` 的采集来源标识。 |
| `recorder.telemetry` | `object` | `{}` | 录制打点参数（当前无配置项）。 |
| `recorder.trim.allow_tools` | `array` | `[]` |  |
| `recorder.version` | `object` | `{}` | 剧本版本管理参数（当前无配置项）。 |

## replay

> replay engine: request matching, latency shaping, fault injection, probe-synced replay

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `replay.fallback.on_miss` | `object` | `"error"` | 无匹配，或选中候选后二次加载失败时的处理策略；仓库枚举、索引构建和批量加载错误不回退。 |
| `replay.fault.enabled` | `boolean` | `false` |  |
| `replay.fault.error_code` | `object` | `-` |  |
| `replay.fault.heavy_tail_ms` | `integer` | `0` |  |
| `replay.fault.heavy_tail_prob` | `number` | `0.0` |  |
| `replay.fault.mid_stream_after` | `object` | `-` |  |
| `replay.fault.reset_after` | `object` | `-` |  |
| `replay.hook.execution.cli.allowed_programs` | `array` | `[]` |  |
| `replay.hook.execution.cli.enabled` | `boolean` | `true` |  |
| `replay.hook.execution.cli.timeout_ms` | `integer` | `30000` |  |
| `replay.matcher.select` | `object` | `"latest"` | 同 key 多候选时的选择策略（候选已按录制时间稳定排序，选择可复现）。 |
| `replay.probe.enabled` | `boolean` | `false` |  |
| `replay.probe.max_concurrency` | `integer` | `64` | 探针并发上限（启动期资源限制，不做热调）。 |
| `replay.probe.max_tokens` | `integer` | `1` |  |
| `replay.probe.mode` | `string` | `"sync"` | 探针模式：async 仅测量；sync 门控首包/流尾。 |
| `replay.probe.on_error` | `object` | `"fallback_direct"` | 探针失败/超时时的回退策略。 |
| `replay.probe.strip_tools` | `boolean` | `true` |  |
| `replay.probe.sync_tail` | `object` | `"burst"` | sync 模式下真实流尾之后的尾段节奏。 |
| `replay.probe.timeout_ms` | `integer` | `30000` |  |
| `replay.seed` | `integer` | `42` |  |
| `replay.shaping.direct.tpot_ms` | `integer` | `20` |  |
| `replay.shaping.direct.ttft_ms` | `integer` | `50` |  |
| `replay.shaping.mode` | `string` | `"direct"` |  |
| `replay.shaping.model.base.tpot_ms` | `integer` | `20` |  |
| `replay.shaping.model.base.ttft_ms` | `integer` | `50` |  |
| `replay.shaping.model.kv.cache_hit_rate` | `number` | `0.0` |  |
| `replay.shaping.model.pd.separated` | `boolean` | `false` |  |
| `replay.shaping.model.prefix.tokens_per_ms` | `number` | `100.0` |  |
| `replay.shaping.model.queue.limit` | `integer` | `100` |  |

## script_store

> script store: versioned file storage and metadata

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `script_store.root` | `string` | `"data/scripts"` |  |

## control

> control planes: runtime / script / account / state

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `control.account` | `object` | `{}` | 账号管理面参数（当前无配置项）。 |
| `control.runtime` | `object` | `{}` | 运行控制面参数（当前无配置项）。 |
| `control.script` | `object` | `{}` | 剧本管理面参数（当前无配置项）。 |
| `control.state.state_file` | `string` | `"data/control-state.json"` |  |

## telemetry

> telemetry export: ingest, correlation, buffering, export

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `telemetry.buffer_capacity` | `integer` | `1024` |  |
| `telemetry.export_path` | `string` | `"data/telemetry.ndjson"` |  |
| `telemetry.flush_interval_ms` | `integer` | `50` |  |

## tool

> E2B tool trace

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `tool.protocol.targets` | `array` | `[]` | 会话使用首个端点。主动执行按实例序号循环分配端点。 |
| `tool.trace.root` | `string` | `"data/tool"` |  |
