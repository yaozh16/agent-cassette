# 配置参考

> 本文档由 config_gen 从配置 schema 自动生成，请勿手改。

## gateway

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `gateway.auth.enabled` | `boolean` | `false` |  |
| `gateway.control` | `object` | `-` |  |
| `gateway.protocol` | `object` | `-` |  |
| `gateway.router.default_mode` | `string` | `"replay"` |  |
| `gateway.router.mode_enable` | `object` | `{"forward":true,"mixed":true,"record":true,"replay":true,"replay-proxy":true}` | 各模式启用开关；未列出的模式视为禁用，字段整体缺省 = 全部启用。 |
| `gateway.telemetry` | `object` | `-` |  |
| `gateway.transport.listen_addr` | `string` | `-` |  |
| `gateway.transport.tls_cert` | `object` | `-` |  |
| `gateway.transport.tls_key` | `object` | `-` |  |

## proxy

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `proxy.account` | `object` | `-` |  |
| `proxy.forward.recording` | `boolean` | `false` |  |
| `proxy.governance.burst` | `integer` | `20` |  |
| `proxy.governance.enabled` | `boolean` | `false` |  |
| `proxy.governance.rate_per_sec` | `integer` | `10` |  |
| `proxy.provider.api_base` | `string` | `-` |  |
| `proxy.provider.api_key_env` | `string` | `-` |  |
| `proxy.provider.model` | `string` | `-` |  |
| `proxy.provider.provider` | `string` | `-` |  |
| `proxy.telemetry` | `object` | `-` |  |
| `proxy.trajectory` | `object` | `-` |  |

## recorder

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `recorder.builder` | `object` | `-` |  |
| `recorder.format.provider` | `string` | `"openai"` |  |
| `recorder.session` | `object` | `-` |  |
| `recorder.telemetry` | `object` | `-` |  |
| `recorder.trim.allow_tools` | `array` | `[]` |  |
| `recorder.version` | `object` | `-` |  |

## replay

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `replay.fault.enabled` | `boolean` | `false` |  |
| `replay.fault.error_code` | `object` | `-` |  |
| `replay.fault.heavy_tail_ms` | `integer` | `0` |  |
| `replay.fault.heavy_tail_prob` | `number` | `0.0` |  |
| `replay.fault.mid_stream_after` | `object` | `-` |  |
| `replay.fault.reset_after` | `object` | `-` |  |
| `replay.matcher.strategy` | `string` | `-` |  |
| `replay.probe.enabled` | `boolean` | `false` |  |
| `replay.probe.max_concurrency` | `integer` | `64` | 探针并发上限（启动期资源限制，不做热调）。 |
| `replay.probe.max_tokens` | `integer` | `1` |  |
| `replay.probe.mode` | `string` | `"sync"` | 探针模式：async 仅测量；sync 门控首包/流尾。 |
| `replay.probe.on_error` | `object` | `"fallback_direct"` | 探针失败/超时时的回退策略。 |
| `replay.probe.strip_tools` | `boolean` | `true` |  |
| `replay.probe.sync_tail` | `object` | `"burst"` | sync 模式下真实流尾之后的尾段节奏。 |
| `replay.probe.timeout_ms` | `integer` | `30000` |  |
| `replay.seed` | `integer` | `42` |  |
| `replay.shaping.direct.tpot_ms` | `integer` | `-` |  |
| `replay.shaping.direct.ttft_ms` | `integer` | `-` |  |
| `replay.shaping.mode` | `string` | `"direct"` |  |
| `replay.shaping.model.base.tpot_ms` | `integer` | `-` |  |
| `replay.shaping.model.base.ttft_ms` | `integer` | `-` |  |
| `replay.shaping.model.kv.cache_hit_rate` | `number` | `0.0` |  |
| `replay.shaping.model.pd.separated` | `boolean` | `false` |  |
| `replay.shaping.model.prefix.tokens_per_ms` | `number` | `100.0` |  |
| `replay.shaping.model.queue.limit` | `integer` | `100` |  |

## script_store

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `script_store.root` | `string` | `-` |  |

## control

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `control.account` | `object` | `-` |  |
| `control.runtime` | `object` | `-` |  |
| `control.script` | `object` | `-` |  |

## telemetry

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `telemetry.buffer_capacity` | `integer` | `1024` |  |
| `telemetry.export_path` | `string` | `-` |  |
| `telemetry.flush_interval_ms` | `integer` | `50` |  |

