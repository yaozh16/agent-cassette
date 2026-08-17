# 配置参考

AgentCassette 使用单个 TOML 配置文件，路径为启动命令的第一个参数（缺省 `config.toml`）。完整模板见仓库根目录 [config.example.toml](../../config.example.toml)。

配置结构**不做扁平化**：每个子模块一个 section，上层只组装、不感知内部字段。标注"预留"的 section 当前为空占位，字段变化不影响兼容。

## 顶层结构

```toml
[gateway]        # HTTP 接入
[proxy]          # 真实转发、治理、账号、Provider
[recorder]       # 录制 → 剧本
[replay]         # 回放、匹配、整形、故障
[script_store]   # 剧本仓库
[control]        # 控制面（预留）
[telemetry]      # 遥测导出
```

## gateway

### gateway.transport

| 字段 | 默认 | 说明 |
|---|---|---|
| `listen_addr` | 必填 | 监听地址，如 `127.0.0.1:8080` |
| `tls_cert` | 无 | TLS 证书路径；与 `tls_key` 同时给出时启用 HTTPS |
| `tls_key` | 无 | TLS 私钥路径 |

### gateway.router

| 字段 | 默认 | 说明 |
|---|---|---|
| `default_mode` | `replay` | 启动模式：`forward` / `replay` / `mixed` |
| `enabled_modes` | 全部开启 | 可访问的模式路径集合：`forward` / `record` / `replay` / `mixed`，未列出的模式返回 404 |

### gateway.auth

| 字段 | 默认 | 说明 |
|---|---|---|
| `enabled` | `false` | 预留；当前版本不校验鉴权 |

### gateway.protocol / gateway.control / gateway.telemetry

预留 section。

## proxy

### proxy.forward

| 字段 | 默认 | 说明 |
|---|---|---|
| `recording` | `false` | `true` 时转发同时录制轨迹并产出剧本（record 模式） |

### proxy.governance

| 字段 | 默认 | 说明 |
|---|---|---|
| `enabled` | `false` | 启用令牌桶限流与计费计数 |
| `rate_per_sec` | `10` | 令牌补充速率（请求/秒） |
| `burst` | `20` | 令牌桶容量（突发上限） |

### proxy.account

预留 section。当前为单账号直连（由 `proxy.provider` 决定），账号池为后续扩展。

### proxy.provider

| 字段 | 说明 |
|---|---|
| `provider` | Provider 名。`anthropic` 使用 Anthropic 适配器；其它值走 OpenAI 兼容适配器 |
| `model` | 默认模型名，如 `GLM-5.2` |
| `api_base` | Provider 基础地址，如 `http://113.46.219.251:8080/v1` |
| `api_key_env` | **API Key 所在环境变量名**（不直接写 key），启动时读取，未设置则启动失败 |

内置示例（自建 dashscope 后端）：

```toml
[proxy.provider]
provider = "dashscope"
model = "GLM-5.2"
api_base = "http://113.46.219.251:8080/v1"
api_key_env = "DASHSCOPE_API_KEY"
```

任何 OpenAI 兼容后端（deepseek / openrouter / zhipu 等）只需替换 `api_base`、`api_key_env` 与 `model`；Anthropic 协议后端设 `provider = "anthropic"`。

### proxy.trajectory / proxy.telemetry

预留 section。

## recorder

### recorder.trim

| 字段 | 默认 | 说明 |
|---|---|---|
| `allow_tools` | `[]` | 工具调用保留列表；空列表表示全部保留 |

### recorder.format

| 字段 | 默认 | 说明 |
|---|---|---|
| `provider` | `openai` | 剧本格式投影：`openai` / `anthropic` / `custom` |

### recorder.session / recorder.builder / recorder.version / recorder.telemetry

预留 section。

## replay

### replay

| 字段 | 默认 | 说明 |
|---|---|---|
| `seed` | `42` | 扰动随机种子（与 request_id 联合派生，保证同请求确定性） |

### replay.matcher

| 字段 | 默认 | 说明 |
|---|---|---|
| `strategy` | 必填 | `exact` / `prefix` / `max_match` / `structured` |

### replay.shaping

| 字段 | 默认 | 说明 |
|---|---|---|
| `mode` | `direct` | `direct` / `model` / `recorded` |

### replay.shaping.direct

| 字段 | 默认 | 说明 |
|---|---|---|
| `ttft_ms` | `50` | 首 chunk 延迟（毫秒） |
| `tpot_ms` | `20` | 后续逐 chunk 间隔（毫秒） |

### replay.shaping.model

模型化整形（模拟推理服务负载特征）：

| 字段 | 默认 | 说明 |
|---|---|---|
| `model.base.ttft_ms` | `50` | 基础 TTFT |
| `model.base.tpot_ms` | `20` | 基础 TPOT |
| `model.queue.limit` | `100` | 并发上限，超过后按超出比例放大 TTFT（负载感知） |
| `model.kv.cache_hit_rate` | `0.5` | 前缀缓存命中率，越高 prefill 开销越小 |
| `model.prefix.tokens_per_ms` | `100.0` | 前缀长度 → prefill 增量耗时换算 |
| `model.pd.separated` | `false` | PD 分离：开启时 TTFT 增加 50%、TPOT 减半 |

### replay.shaping.recorded

无参数。按录制时逐 chunk 时间戳回放（保真度最高档）。

### replay.fault

| 字段 | 默认 | 说明 |
|---|---|---|
| `enabled` | `false` | 总开关 |
| `heavy_tail_ms` | `0` | 重尾额外延迟（毫秒） |
| `heavy_tail_prob` | `0.0` | 重尾概率（0~1），命中时给非首个 chunk 叠加延迟 |
| `mid_stream_after` | 无 | 在第 N 个 chunk 后插入约 1s 停顿 |
| `reset_after` | 无 | 在第 N 个 chunk 后提前断流 |
| `error_code` | 无 | 直接返回注入错误，如 `"rate_limit_exceeded"` |

### replay.telemetry

预留 section。

## script_store

| 字段 | 默认 | 说明 |
|---|---|---|
| `root` | `data/scripts` | 剧本根目录，结构为 `<root>/<id>/v<版本>.json` |

## control

`control.runtime` / `control.script` / `control.account` 均为预留 section。服务组管理走控制面 API（`/internal/groups...`），也可在启动配置中预置：

```toml
[service_groups.demo]
[service_groups.demo.policy]               # 缺省继承默认组策略
mode = "replay"
seed = 42
[service_groups.demo.policy.shaping]
mode = "direct"
[service_groups.demo.policy.shaping.direct]
ttft_ms = 50
tpot_ms = 20
[service_groups.demo.scripts]
root = "data/groups/demo/scripts"          # 创建时复制全局剧本集
candidates = []                            # 空 = 组内全部可用
```

## telemetry

| 字段 | 默认 | 说明 |
|---|---|---|
| `export_path` | `data/telemetry.ndjson` | 遥测 NDJSON 输出路径（追加写） |
| `buffer_capacity` | `1024` | 事件缓冲容量 |
| `flush_interval_ms` | `50` | 定时刷盘间隔（毫秒） |

## 运行期与启动期的关系

- 配置只在**启动时**读取；运行期策略通过 `PUT /internal/policy`（默认组）或 `PUT /internal/groups/<id>/policy`（服务组）热调整（见 [API 参考](api.zh.md)），重启后恢复为配置值
- Provider API Key 通过环境变量注入，不写入配置文件
- 修改剧本文件后需重启服务（回放侧有缓存，见 [故障排查](troubleshooting.zh.md)）
