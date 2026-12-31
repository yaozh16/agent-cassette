# API 参考

## HTTP 端点

| 方法 | 路径 | 说明 |
|---|---|---|
| POST | `/mode/<mode>/v1/chat/completions` | 默认组模式端点（mode = forward / record / replay / mixed） |
| POST | `/mode/record/sessions/<session>/v1/chat/completions` | 默认组录制：URL 中的 session 决定剧本 id（懒创建） |
| POST | `/mode/replay/sessions/<tape>/<instance>/v1/chat/completions` | 默认组锁带回放：固定磁带，按实例与客户端 IP 隔离链内进度，见[匹配契约](../architecture/10-replay-session-lock.zh.md) |
| DELETE | `/internal/replay/sessions/<tape>/<instance>` | 释放该磁带和实例的全部回放游标，含所有客户端 IP 对应的进度；重复释放返回 `released=false` |
| POST | `/groups/<group>/<mode>/v1/chat/completions` | 服务组模式端点（同上，按组隔离） |
| POST | `/groups/<group>/record/sessions/<session>/v1/chat/completions` | 服务组录制：URL 中的 session 决定剧本 id |
| POST | `/v1/chat/completions` | 兼容别名：默认组 + 策略默认模式 |
| GET | `/healthz` | 健康检查，返回 `ok` |
| GET | `/internal/policy` | 查看默认组运行策略 |
| PUT | `/internal/policy` | 热更新默认组策略（全量替换，缺省字段回落默认值） |
| GET | `/internal/groups` | 服务组列表（含默认组） |
| POST | `/internal/groups` | 创建服务组（复制全局剧本集；可选 `id`） |
| GET/PUT | `/internal/groups/{group}/policy` | 组级策略查看 / 热更新 |
| GET/PUT | `/internal/groups/{group}/scripts` | 组候选剧本查看 / 设置（空 = 全部可用） |
| PUT | `/internal/groups/{group}/modes` | 运行期更新组启用模式集合 |
| DELETE | `/internal/groups/{group}` | 删除服务组（不影响全局剧本） |
| GET/PUT | `/internal/governance` | 治理参数查看 / 热更新（enabled / rate_per_sec / burst） |
| GET | `/internal/billing` | 计费累计 token 与治理配置 |
| GET | `/internal/scripts` | 全局剧本 / session 元数据列表 |
| POST | `/internal/scripts` | 导入剧本（导出格式 `{provider, script}` 或裸 Script；新 id 为 v1，已存在则追加新版本） |
| GET | `/internal/scripts/{id}` | 剧本详情（最新健康版本响应含 ETag；可选 `?version=N`；缺失 404，损毁返回只读状态） |
| GET | `/internal/scripts/{id}/export?provider=openai` | 跨 Provider 标准格式导出 |
| DELETE | `/internal/scripts/{id}` | 删除剧本：移除全局仓库全部版本，并级联删除所有服务组中的同名副本 |
| GET | `/internal/telemetry?limit=N` | 最近 N 条遥测事件（默认 100，上限 1024） |
| GET | `/internal/calibration` | 定时精度自校准报告 |
| GET | `/internal/scripts/health` | 剧本健康扫描（ok / missing / corrupted，暴露列表不可见的坏剧本） |
| PUT | `/internal/scripts/{id}` | 编辑剧本（须携带 GET 返回的 `If-Match`；陈旧 revision 412 / 缺少条件 428 / 缺失 404 / 损毁 409 / 校验失败 422 / 成功 204） |
| GET | `/internal/schema` | 配置 root schema（`AppConfig::schema()`，web 动态表单按 `#/$defs/<Type>` 取子 schema） |
| GET | `/internal/upstreams` | 查看全部 Upstream 脱敏记录、模型目录与默认连接 |
| POST | `/internal/upstreams` | 真实探测模型目录并注册 Upstream |
| PUT | `/internal/upstreams/{id}` | 真实探测后全量替换 Upstream；`credential=null` 保留原凭据 |
| DELETE | `/internal/upstreams/{id}` | 删除 Upstream；删除默认项时自动选择下一可用项 |
| PUT | `/internal/upstreams/{id}/default` | 将已启用 Upstream 设为默认连接 |
| POST | `/internal/upstreams/{id}/test` | 使用后端凭据真实读取模型目录并返回耗时 |

## E2B 工具调用

使用 `agent-cassette -c config.toml tool` 可以单独启动工具服务，只需配置沙箱和监听地址。完整网关也提供相同端点。

```toml
[gateway.transport]
listen_addr = "127.0.0.1:28652"

[[tool.protocol.targets]]
sandbox_url = "http://127.0.0.1:49983"
# token_env = "E2B_ENVD_ACCESS_TOKEN"
```

每个目标指向一个已分配沙箱的 envd 根地址。服务在真实调用时从可选的 `token_env` 环境变量读取访问令牌。录制及转发使用第一个目标。单独做响应回放时可以省略目标配置。请求体上限为 64 MiB，服务收齐请求体后转发。响应按块中继，录制器在单次调用结束时将请求、响应内容和各块的时间偏移写入 `tool.trace.root`。

| 方法 | 路径 | 用途 |
|---|---|---|
| POST | `/internal/tool/sessions` | 传入 `{"mode":"record"}` 或 `{"mode":"forward"}`，取得会话 ID 和端点前缀 |
| 任意 | `/tool/{id}/{path}` | 在端点前缀后附加 envd 原生路径及查询参数，发送工具请求 |
| DELETE | `/internal/tool/sessions/{id}` | 关闭会话。录制会话在所有响应完整送达后封存 trace |
| GET | `/internal/tool/traces/{id}` | 查询开始时刻、调用数和完整性。中断的 trace 标记为 `complete=false`，发起回放返回 HTTP 409 |
| POST | `/internal/tool/sessions` | 传入 `{"mode":"replay","trace_id":"…"}` 创建响应回放会话。可选 `event_interval_ms` 指定模拟时延，缺省使用录制时延 |
| POST | `/internal/tool/runs` | 传入 `{"trace_id":"…","instances":2,"concurrency":2}`，按录制的开始时刻执行。可选 `fixed_interval_ms` 指定同一实例连续请求的计划发起间隔 |
| GET / DELETE | `/internal/tool/runs/{id}` | 查询运行统计或请求取消 |

Agent 使用会话端点作为沙箱地址。例如录制 `GET /tool/{id}/files?path=/tmp/report` 后，关闭录制会话，再对回放会话端点发送同一文件读取请求，即可取回录制内容。每个回放会话独立消费 trace，相同请求按录制顺序匹配，未命中返回 HTTP 404。

Python SDK 可以直接连接上述数据端点。下面的 `session` 是创建录制或回放会话时返回的 JSON 对象。

```python
from e2b import Sandbox

sandbox = Sandbox.connect(
    session["id"],
    debug=True,
    sandbox_url="http://127.0.0.1:28652" + session["endpoint"],
    http_version="1.1",
)
result = sandbox.commands.run("pwd")
```

主动执行按实例序号循环分配配置的沙箱。同一实例按开始顺序发起调用，录制时重叠的响应流可以并行消费。进程 PID 和文件监听器 ID 在各实例中独立绑定。所有实例共用 `concurrency` 并发额度。每个实例需要独立文件系统时，为每个实例配置独立的目标。运行统计中的 `execution_us` 和 `dispatch_late_us` 分别是执行耗时与调度延迟的累计值。遥测按运行 ID、实例序号和调用序号关联。取消运行会停止调度并关闭在途 HTTP 请求，目标沙箱由分配方管理。

## Upstream 管理

Upstream 注册和修改不是单纯保存表单。后端依次校验 URL 与凭据、调用真实 Provider 模型目录、确认 `default_model` 存在，全部成功后才原子写入 catalog。转发和 replay probe 都从同一个 `UpstreamService` 解析连接。

注册请求示例：

```json
{
  "id": "primary",
  "name": "Primary MaaS",
  "kind": "openai_compatible",
  "base_url": "https://provider.example/v1",
  "default_model": "model-id",
  "credential": {
    "source": "environment",
    "name": "PROVIDER_API_KEY"
  },
  "enabled": true,
  "make_default": true
}
```

`kind` 可取 `openai_compatible` 或 `anthropic`。凭据支持两种只写输入：

- `{"source":"environment","name":"PROVIDER_API_KEY"}`：运行时从环境变量读取；
- `{"source":"managed","value":"..."}`：由服务托管，写入运行目录下权限受限的 catalog。

列表响应不会返回 Key。托管凭据只显示 `{"source":"managed"}`；环境变量凭据显示变量名及当前进程是否可读：

```json
[
  {
    "id": "primary",
    "name": "Primary MaaS",
    "kind": "openai_compatible",
    "base_url": "https://provider.example/v1",
    "default_model": "model-id",
    "models": ["model-id", "another-model"],
    "credential": {
      "source": "environment",
      "name": "PROVIDER_API_KEY",
      "available": true
    },
    "enabled": true,
    "is_default": true
  }
]
```

模型解析优先使用请求中的 model：`<upstream-id>/<model-id>` 可明确指定连接；不带连接前缀的 model 只有在全部启用连接中唯一时才直接匹配，否则回落到默认 Upstream 的 `default_model`。

## LLM 端点

请求体为 OpenAI chat completions 格式（路径中的 mode 决定行为：record = 转发并录制），核心字段：

```json
{
  "model": "model-id",
  "messages": [{"role": "user", "content": "你好"}],
  "stream": true
}
```

响应为 SSE 流：每行 `data: {chunk}`，结束标记 `data: [DONE]`。

### 请求头

| 头 | 说明 |
|---|---|
| `x-session-id` | 会话 id（可选）。优先级低于 URL 中的 session 段；缺省自动生成 UUID |
| `x-mockllm-ttft-ms` | 逐流覆盖首 chunk 延迟（整形 override） |
| `x-mockllm-tpot-ms` | 逐流覆盖逐 chunk 间隔（整形 override） |

session 优先级：**路径 session（仅录制档存在）> `x-session-id` 头 > 自动 UUID**。录制时 session 即剧本 id，同一 session 再次录制会版本递增（v1 → v2）。

### 错误

- `400`：请求体非法 / 被限流
- `404`：模式未启用（`mode_enable`）或服务组不存在
- `502`：回放无匹配剧本（`no script node matched`）或真实 Provider 转发失败

## 运行策略

`GET/PUT /internal/policy` 操作**默认组**；服务组用 `GET/PUT /internal/groups/<id>/policy`。策略 JSON 结构相同（`PUT` 为全量替换，未给出的字段使用默认值）：

```json
{
  "mode": "replay",
  "seed": 42,
  "shaping": {
    "mode": "direct",
    "direct": {"ttft_ms": 50, "tpot_ms": 20}
  },
  "fault": {
    "enabled": false,
    "heavy_tail_ms": 0,
    "heavy_tail_prob": 0.0,
    "mid_stream_after": null,
    "reset_after": null,
    "error_code": null
  },
  "proxy": {"recording": false}
}
```

字段含义：

| 字段 | 说明 |
|---|---|
| `mode` | 默认组别名路径使用的模式：`forward` / `replay` / `mixed` |
| `seed` | 扰动随机种子 |
| `shaping.mode` | `direct` / `model` / `recorded` |
| `shaping.direct` | direct 档参数（`ttft_ms` / `tpot_ms`） |
| `fault` | 故障注入参数（同配置节，见 [配置参考](configuration.zh.md#replay)） |
| `proxy.recording` | 转发时是否录制 |
| `model` | model 档整形参数覆盖：`ttft_ms` / `tpot_ms` / `queue_limit` / `cache_hit_rate` / `tokens_per_ms` / `pd_separated`，缺省用启动配置 |

## 校准报告

`GET /internal/calibration` 返回：

```json
{
  "samples": 50,
  "mean_error_ms": 0.31,
  "p99_error_ms": 1.02,
  "max_error_ms": 1.31
}
```

## 剧本文件格式

剧本存储在 `script_store.root`（默认 `data/scripts/`），每个版本两个文件：
`v<版本>.meta.json`（元数据）与 `v<版本>.nodes.jsonl`（每行一个节点）。
录制追加节点只追加一行并重写小 meta 文件，长会话无整文件写放大。`meta.json` 示例：

```json
{
  "meta": {
    "id": "demo-001",
    "name": "recorded model",
    "version": 1,
    "created_at_us": 1720000000000000,
    "node_count": 1,
    "source_session": "demo-001",
    "provider": "openai-compatible",
    "model": "model-id",
    "tags": []
  }
}
```

默认服务不持久化完整请求快照；旧版 `meta.json` 中遗留的 `request_raw` 字段会在读取时忽略，并在下一次写入元数据时移除。
开启 `recorder.session.retain_request_raw` 后，每次录制会把触发剧本的原始 LLM 请求写入 meta 的 `request_raw` 字段（同 session 多次录制保留首个请求）。
开启 `recorder.actrail.enabled` 后，每次录制成功会把原始请求以 `X-Actrail-*` 元数据 POST 到配置的 actrail-kv receiver（`POST /requests`），用于 actrail-kv 的 KV 结构诊断。
当 `recorder.actrail.session_source = "recorder"` 时，直推请求额外携带 `X-Actrail-Session-Key`，其值为本次录制 session id（客户端发送 `x-session-id` 时即客户端会话；否则为 agent-cassette 生成的 UUID）。

`v1.nodes.jsonl` 每行一个节点（追加录制时直接 append 一行）：

```json
{"match_key": {"type": "prefix", "value": "用一句话介绍你自己"}, "response": {"chunks": [{"delta": "你好", "ts_ms": 10}, {"delta": "，我是 Agent Cassette。", "ts_ms": 30}], "ttft_ms": 10, "output_duration_us": 20000, "output_tokens": 3, "tpot_ms": 10.0, "finish_reason": "stop"}, "weight": 1.0}
```

### match_key 三种形态

```json
{"type": "exact", "value": "完整内容签名"}
{"type": "prefix", "value": "内容前缀"}
{"type": "structured", "value": {"model": "model-id", "first_role": "user", "prefix": "可选前缀"}}
```

内容签名为所有消息 `content` 的拼接。多个节点可共存（如不同分支），节点自身的 match_key 决定匹配语义；同时命中时依次选择 exact、最长 prefix、structured 最高分。structured 得分相同时保持稳定首胜 key，不把不同 key 混为候选。同一优先命中的 key 等价类存在多个跨剧本候选时，再按 `latest`、`first`、`weighted` 或 `seed` 选择；`weight` 仅用于 `weighted`。

`output_tokens` 优先取自 Provider 流末尾的 usage，`output_duration_us` 是首个到末个有效输出的到达时间。`tpot_ms = output_duration_us / (output_tokens - 1) / 1000`。Provider 未返回可靠 token 数或输出不足两个 token 时，三者中的不可用指标会省略，不再用 chunk 数估算 TPOT。

### 剧本存储与更新

- 同 session 录制**就地追加节点，版本不变**；版本号由手动导入 / 管理路径递增
- 手工放置剧本：把 `v1.meta.json` 与 `v1.nodes.jsonl` 放入 `<root>/<id>/` 后重启服务（启动时重建索引）
- 跨 Provider 导入导出使用 `POST /internal/scripts` 和 `GET /internal/scripts/{id}/export?provider=<provider>`，支持 openai、anthropic 和 custom 格式。
- web 编辑剧本走 `GET/PUT /internal/scripts/{id}`：GET 返回持久 revision 的 ETag，PUT 通过 `If-Match` 条件写防止覆盖并发录制；**就地更新不换版本**，服务端校验 id / version / node_count / match_key / weight 等一致性，写入后重读确认可加载；修改自动 bump revision，回放索引下次请求重建，**无需重启**；缺失（404）与损毁（409）状态禁止修改

## 遥测事件

遥测为 NDJSON，每行一个事件，统一结构：

```json
{"ts_us": 1720000000000000, "session_id": "demo-001", "request_id": "uuid", "container": "replay", "kind": "replay.chunk", "detail": {"chunk_index": 0, "delay_ms": 50}}
```

事件清单：

事件统一带 `group` 字段（默认组为 `default`），可按组聚合：

| container | kind | detail 关键字段 |
|---|---|---|
| gateway | `edge.request` | `mode`（当前模式） |
| gateway | `edge.error` | `error`（错误信息） |
| replay | `replay.match` | `script` / `node` / `reset_after` |
| replay | `replay.chunk` | `chunk_index` / `delay_ms` |
| replay | `replay.reset` | `after`（断流位置） |
| proxy | `trajectory_recorded` | `script_id` / `version` |
| recorder | `script_produced` | `script_id` / `version` |

按 `request_id` 关联即可还原一次请求的完整轨迹（匹配、逐 chunk 延迟、断流、录制产物），分析示例见 [观测指南](guides/observability.zh.md)。

## 会话与组内副本查询

`GET /internal/sessions` 按 session ID 合并持久资产的 `source_session` 与近期事件。支持 `group`、`q`、`offset`、`limit`。响应含 `items`、`total`、`window`。条目含 `session_id`、`assets`、`recent_groups`、`recent_event_count`、`first_event_us`、`last_event_us`。组筛选只依据近期事件关联。

`GET /internal/groups/{group}/scripts/{id}` 读取组内实际副本，不受回放候选范围过滤。不存在返回 404，损坏返回 409。默认组读取全局仓库。

`GET /internal/telemetry` 支持 `group`、`session`、`request`、`kind`、`from_us`、`to_us`、`limit`。先筛选当前进程近期事件窗口，再按数量截取。返回事件数组，时间参数使用微秒。
