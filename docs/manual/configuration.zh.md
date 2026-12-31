# 配置参考

<!--
由 agent-cassette gen-config 从配置 schema 自动生成，请修改 schema 后重新生成。
-->

## operation_directory

> instance-scoped base directory for relative runtime paths

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `operation_directory.root` | `string` | `"."` | Base directory for relative runtime paths. Relative values are resolved from the process working directory. |

## gateway

> unified gateway: HTTP/HTTPS listening, protocol parsing, auth/rate-limit, mode routing

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `gateway.auth.enabled` | `boolean` | `false` | Authentication switch. Not implemented yet. |
| `gateway.control` | `object` | `{}` | Gateway control endpoint settings. Reserved for future configuration. |
| `gateway.protocol` | `object` | `{}` | Gateway protocol settings. Reserved for future configuration. |
| `gateway.router.default_mode` | `string` | `"replay"` | Request mode: forward = upstream response, replay = script response, mixed = shaped upstream response, replay-proxy = probe-synchronized script response. Must be enabled in mode_enable. |
| `gateway.router.mode_enable` | `object` | `{"forward":true,"mixed":true,"record":true,"replay":true,"replay-proxy":true}` | Enable individual mode endpoints. If this table is omitted, all modes are enabled. If provided, omitted switches are disabled. |
| `gateway.router.mode_enable.forward` | `boolean` | `false` | Enable upstream forwarding endpoints. |
| `gateway.router.mode_enable.mixed` | `boolean` | `false` | Enable upstream forwarding with response timing adjustments. |
| `gateway.router.mode_enable.record` | `boolean` | `false` | Enable forwarding endpoints that record responses into scripts. |
| `gateway.router.mode_enable.replay` | `boolean` | `false` | Enable script replay endpoints. |
| `gateway.router.mode_enable.replay-proxy` | `boolean` | `false` | Enable script replay synchronized with a real upstream probe. |
| `gateway.telemetry` | `object` | `{}` | Gateway telemetry settings. Reserved for future configuration. |
| `gateway.transport.listen_addr` | `string` | `"127.0.0.1:28652"` | Listen IP address and port, such as 127.0.0.1:28652. A bare port binds to 127.0.0.1. |
| `gateway.transport.tls_cert` | `object` | `-` | Optional TLS certificate file, relative to operation_directory.root. Set together with tls_key to enable HTTPS. |
| `gateway.transport.tls_key` | `object` | `-` | Optional TLS private key file, relative to operation_directory.root. Must be configured together with tls_cert. |

## proxy

> real forward service: upstream-backed provider adapters, governance, trajectory, probe timing

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `proxy.account` | `object` | `{}` | Upstream account settings. Reserved for future configuration. |
| `proxy.forward.recording` | `boolean` | `false` | Record forwarded requests and responses into scripts when enabled. |
| `proxy.governance.burst` | `integer` | `20` | Maximum token bucket capacity in requests, including the initial burst. |
| `proxy.governance.enabled` | `boolean` | `false` | Enable request rate limiting using a shared token bucket. |
| `proxy.governance.rate_per_sec` | `integer` | `10` | Token refill rate in requests per second. Must be greater than zero when enabled. |
| `proxy.provider.api_base` | `string` | `-` | Provider API base URL used for first-start registration. |
| `proxy.provider.api_key_env` | `string` | `-` | Name of the environment variable containing the provider API key. Store the variable name here, not the key. |
| `proxy.provider.model` | `string` | `-` | Default model ID. Must exist in the real upstream model catalog before registration. |
| `proxy.provider.provider` | `string` | `-` | Display name of the upstream registered on first startup. Does not determine its protocol or model. |
| `proxy.telemetry` | `object` | `{}` | Forwarding telemetry settings. Reserved for future configuration. |
| `proxy.trajectory` | `object` | `{}` | Request trajectory settings. Reserved for future configuration. |

## recorder

> recording and script production: session capture, script build, tool trim, format, versioning

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `recorder.actrail.agent_key` | `object` | `-` | Optional agent identifier included in Actrail comparison metadata. Omit to leave unset. |
| `recorder.actrail.capture.api_url` | `string` | `""` | Actrail web REST API base URL, for example http://127.0.0.1:18080. An empty value makes capture unavailable. |
| `recorder.actrail.capture.timeout_ms` | `integer` | `5000` | Timeout for each capture API request in milliseconds. |
| `recorder.actrail.enabled` | `boolean` | `false` | Push original requests to the Actrail receiver after successful recording. Requires receiver_url and endpoint_key. |
| `recorder.actrail.endpoint_key` | `string` | `"llm-primary"` | Endpoint identifier included in Actrail comparison metadata. |
| `recorder.actrail.model_deployment_key` | `object` | `-` | Optional model deployment identifier included in Actrail comparison metadata. Omit to leave unset. |
| `recorder.actrail.receiver_url` | `string` | `""` | Actrail KV receiver base URL, for example http://127.0.0.1:8089. |
| `recorder.actrail.session_source` | `string` | `"none"` | Session metadata source: none = omit the session ID, recorder = use the recording session ID (client x-session-id takes precedence). |
| `recorder.actrail.source` | `string` | `"agent-cassette"` | Source label attached to Actrail exports. |
| `recorder.builder` | `object` | `{}` | Script construction settings. Reserved for future configuration. |
| `recorder.format.provider` | `string` | `"openai"` | Script formatter: openai = OpenAI format (default), anthropic = Anthropic format, custom = custom format. Other values use the OpenAI formatter. |
| `recorder.hook.execution.cli.allowed_programs` | `array` | `[]` | Allowed executable names or paths, matched exactly. An empty list allows any program. |
| `recorder.hook.execution.cli.enabled` | `boolean` | `true` | Allow CLI hook execution when enabled. |
| `recorder.hook.execution.cli.timeout_ms` | `integer` | `30000` | Maximum duration of each hook process in milliseconds. Must be greater than zero. |
| `recorder.hook.store.path` | `string` | `"data/hook-plans.json"` | Scheduled hook plan JSON file, relative to operation_directory.root. |
| `recorder.session.retain_request_raw` | `boolean` | `false` | Keep the original LLM request in script metadata when enabled. Disabled by default. |
| `recorder.telemetry` | `object` | `{}` | Recording telemetry settings. Reserved for future configuration. |
| `recorder.trim.allow_tools` | `array` | `[]` | Tool names to retain in recorded scripts. An empty list keeps all tool calls. |
| `recorder.version` | `object` | `{}` | Script version settings. Reserved for future configuration. |

## replay

> replay engine: request matching, latency shaping, fault injection, probe-synced replay

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `replay.fallback.on_miss` | `object` | `"error"` | Missing script behavior: error = fail with HTTP 502 (default), forward = forward the original request to the real upstream. Applies to no match or failure to reload a selected script. Repository and index errors do not trigger fallback. |
| `replay.fault.enabled` | `boolean` | `false` | Enable heavy-tail delays, mid-stream pauses, and stream resets. The error_code override is independent of this switch. |
| `replay.fault.error_code` | `object` | `-` | Optional error type string returned in an injected SSE error response instead of script content, even when enabled is false. Omit for normal replay. |
| `replay.fault.heavy_tail_ms` | `integer` | `0` | Extra delay in milliseconds for each selected chunk after the first chunk. |
| `replay.fault.heavy_tail_prob` | `number` | `0.0` | Probability from 0.0 to 1.0 of adding heavy_tail_ms to each chunk after the first. |
| `replay.fault.mid_stream_after` | `object` | `-` | Optional zero-based chunk index at which to add a 1000 ms pause. Omit to disable the pause. |
| `replay.fault.reset_after` | `object` | `-` | Optional zero-based chunk index at which to terminate the stream before emitting that chunk. Omit to disable early termination. |
| `replay.hook.execution.cli.allowed_programs` | `array` | `[]` | Allowed executable names or paths, matched exactly. An empty list allows any program. |
| `replay.hook.execution.cli.enabled` | `boolean` | `true` | Allow CLI hook execution when enabled. |
| `replay.hook.execution.cli.timeout_ms` | `integer` | `30000` | Maximum duration of each hook process in milliseconds. Must be greater than zero. |
| `replay.matcher.select` | `object` | `"latest"` | Candidate selection: latest = newest recording (default), first = oldest recording, weighted = random selection by node weight, seed = uniform random selection. Random choices use the replay seed and request signature. Candidates are ordered by recording time, then script ID. |
| `replay.probe.enabled` | `boolean` | `false` | Enable real upstream probes during replay. The replay-proxy endpoint also enables probing. |
| `replay.probe.max_concurrency` | `integer` | `64` | Maximum concurrent probes. Must be greater than zero. Applied at startup and not changed by runtime policy updates. |
| `replay.probe.max_tokens` | `integer` | `1` | Maximum output tokens requested from the probe upstream. Must be greater than zero. |
| `replay.probe.mode` | `string` | `"sync"` | Probe mode: sync = gate script output on upstream first response and stream completion, async = measure upstream timing without delaying script output. |
| `replay.probe.on_error` | `object` | `"fallback_direct"` | Probe failure behavior: fallback_direct = continue ordinary replay using the prepared tail timing, fail = fail the request. |
| `replay.probe.strip_tools` | `boolean` | `true` | Remove tool definitions and tool choice from probe requests when enabled. |
| `replay.probe.sync_tail` | `object` | `"burst"` | Tail timing after a synchronous probe completes: burst = emit remaining chunks immediately, paced = follow shaping delays, recorded = follow recorded script timestamps. |
| `replay.probe.timeout_ms` | `integer` | `30000` | Probe timeout in milliseconds. Must be greater than zero. |
| `replay.seed` | `integer` | `42` | Seed for reproducible candidate selection and fault timing. |
| `replay.shaping.direct.tpot_ms` | `integer` | `20` | Delay between subsequent response chunks in milliseconds (time per output token setting). |
| `replay.shaping.direct.ttft_ms` | `integer` | `50` | Delay before the first response chunk in milliseconds (time to first token). |
| `replay.shaping.mode` | `string` | `"direct"` | Timing mode: direct = fixed delays, model = delays estimated from load and prefix length, recorded = original script timestamps. Probe behavior is configured separately under replay.probe. |
| `replay.shaping.model.base.tpot_ms` | `integer` | `20` | Delay between subsequent response chunks in milliseconds (time per output token setting). |
| `replay.shaping.model.base.ttft_ms` | `integer` | `50` | Delay before the first response chunk in milliseconds (time to first token). |
| `replay.shaping.model.kv.cache_hit_rate` | `number` | `0.0` | Simulated KV cache hit fraction from 0.0 to 1.0. Higher values reduce first-chunk latency. Values are clamped to this range. |
| `replay.shaping.model.pd.separated` | `boolean` | `false` | Simulate separate prefill and decode stages. When enabled, base first-chunk latency increases by 50% and the inter-chunk delay is halved. |
| `replay.shaping.model.prefix.tokens_per_ms` | `number` | `100.0` | Prefix processing rate in tokens per millisecond. Prefix length divided by this rate adds to first-chunk latency. The effective minimum is 0.001. |
| `replay.shaping.model.queue.limit` | `integer` | `100` | Concurrency threshold above which the model increases first-chunk latency. This models delay and does not reject requests. |

## script_store

> script store: versioned file storage and metadata

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `script_store.root` | `string` | `"data/scripts"` | Shared script storage directory, relative to operation_directory.root. |

## control

> control planes: runtime / script / account / state

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `control.account` | `object` | `{}` | Account control settings. Reserved for future configuration. |
| `control.runtime` | `object` | `{}` | Runtime policy control settings. Reserved for future configuration. |
| `control.script` | `object` | `{}` | Script control settings. Reserved for future configuration. |
| `control.state.state_file` | `string` | `"data/control-state.json"` | Persistent control state JSON file, relative to operation_directory.root. |

## telemetry

> telemetry export: ingest, correlation, buffering, export

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `telemetry.buffer_capacity` | `integer` | `1024` | Maximum number of queued telemetry events. Must be greater than zero. |
| `telemetry.export_path` | `string` | `"data/telemetry.ndjson"` | Telemetry NDJSON output file, relative to operation_directory.root. |
| `telemetry.flush_interval_ms` | `integer` | `50` | Interval between telemetry flushes in milliseconds. Use a positive value. |

## tool

> E2B tool trace

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `tool.protocol.targets` | `array` | `[]` | Allocated E2B sandbox endpoints. Sessions use the first endpoint. Active runs distribute instances cyclically across endpoints. An empty list provides no execution endpoint. |
| `tool.trace.root` | `string` | `"data/tool"` | Tool trace directory, relative to operation_directory.root. |

## mcp

> MCP stdio 网关：录制直通观测 + 回放内容寻址

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `mcp.replay_timing` | `string` | `"recorded"` | Replay timing: recorded = wait for the recorded duration, instant = return immediately. |
| `mcp.root` | `string` | `"data/mcp"` | MCP tape directory, relative to operation_directory.root. |

## vcr

> VCR: transparent record/replay for arbitrary HTTP upstreams (Host-header dispatch)

| 字段 | 类型 | 默认 | 说明 |
|---|---|---|---|
| `vcr.max_body_bytes` | `integer` | `16777216` | Maximum buffered request or response body size in bytes. |
| `vcr.mode` | `string` | `"replay"` | Startup mode: record = forward requests and record traffic, replay = serve matching tape entries. Change at runtime through /internal/vcr/policy. |
| `vcr.origin_timeout_ms` | `integer` | `15000` | Recording upstream timeout in milliseconds. Failures and timeouts are stored as reproducible responses. Set below the client timeout so recording can finish before the client disconnects. |
| `vcr.root` | `string` | `"data/vcr"` | HTTP tape directory, relative to operation_directory.root. |
| `vcr.session` | `string` | `""` | Default tape session name. An empty value requires setting a session through the runtime policy before handling VCR traffic. |
| `vcr.upstreams` | `object` | `{}` | Upstream registry keyed by request Host without a URL scheme. An empty table disables VCR interception. |
