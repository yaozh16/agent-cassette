# 整形与故障注入

目标：精确控制回放响应节奏，并注入 Agent 的异常路径行为。

## 三档整形

| 档位 | 行为 | 典型用途 |
|---|---|---|
| `direct` | 固定 TTFT / TPOT | 稳定节奏的基准测试 |
| `model` | 队列并发 + KV 缓存 + 前缀长度 + PD 分离 | 模拟真实推理服务负载特征 |
| `recorded` | 按录制时间戳 | 保真回放 |

切换整形档位（示例给服务组 `demo` 切到 model；默认组用 `/internal/policy`）：

```bash
curl -X PUT http://127.0.0.1:8080/internal/groups/demo/policy \
  -H 'content-type: application/json' \
  -d '{"mode":"replay","seed":42,"shaping":{"mode":"model","direct":{"ttft_ms":50,"tpot_ms":20}},"fault":{},"proxy":{}}'
```

## 逐流覆盖（per-stream override）

不必改组/全局策略，单个请求通过请求头覆盖整形参数：

```bash
curl -N http://127.0.0.1:8080/groups/demo/replay/v1/chat/completions \
  -H 'content-type: application/json' \
  -H 'x-mockllm-ttft-ms: 500' \
  -H 'x-mockllm-tpot-ms: 100' \
  -d '{"model":"model-id","messages":[{"role":"user","content":"你好"}],"stream":true}'
```

该请求首 chunk 延迟 500ms、逐 chunk 间隔 100ms，其它请求不受影响。这适合在同一剧本下给不同 Agent 制造差异化体验。

## model 档参数实验

`replay.shaping.model.*`（[配置参考](../configuration.zh.md#replayshapingmodel)）：

- `queue.limit`：并发超过上限时 TTFT 按超出比例放大——**并发越高越慢**
- `kv.cache_hit_rate`：命中率越高，prefill 越便宜（TTFT 越小）
- `prefix.tokens_per_ms`：请求前缀越长，TTFT 增量越大
- `pd.separated`：开启后 TTFT +50%、TPOT 减半（prefill / decode 分离）

## 故障注入

在 replay 档通过组级 `fault` 策略叠加扰动（只影响本组）：

```bash
curl -X PUT http://127.0.0.1:8080/internal/groups/demo/policy \
  -H 'content-type: application/json' \
  -d '{"mode":"replay","seed":42,"shaping":{"mode":"direct","direct":{"ttft_ms":50,"tpot_ms":20}},"fault":{"enabled":true,"heavy_tail_ms":2000,"heavy_tail_prob":0.2,"mid_stream_after":3,"reset_after":null,"error_code":null},"proxy":{}}'
```

| 参数 | 效果 | 观察方式 |
|---|---|---|
| `heavy_tail_ms` + `heavy_tail_prob` | 以概率给非首个 chunk 叠加额外延迟 | 遥测 `replay.chunk.delay_ms` 出现大值 |
| `mid_stream_after` | 指定 chunk 后停顿约 1s | 请求级延迟突增 |
| `reset_after` | 指定 chunk 后提前断流 | 遥测 `replay.reset` + SSE `error` 事件 |
| `error_code` | 直接返回注入错误（如 `rate_limit_exceeded`） | 响应为错误 JSON |

错误码注入：

```bash
curl -X PUT http://127.0.0.1:8080/internal/groups/demo/policy \
  -H 'content-type: application/json' \
  -d '{"mode":"replay","seed":42,"shaping":{"mode":"direct","direct":{"ttft_ms":50,"tpot_ms":20}},"fault":{"enabled":true,"error_code":"rate_limit_exceeded"},"proxy":{}}'
```

## mixed 模式

`mode = "mixed"` 时请求真实转发 Provider，同时按策略实时整形（`shaping.direct` + `heavy_tail`）：

```bash
curl -X PUT http://127.0.0.1:8080/internal/groups/demo/policy \
  -H 'content-type: application/json' \
  -d '{"mode":"mixed","seed":42,"shaping":{"mode":"direct","direct":{"ttft_ms":100,"tpot_ms":30}},"fault":{"enabled":true,"heavy_tail_ms":500,"heavy_tail_prob":0.1},"proxy":{}}'
```

注意：断流（`reset_after`）与错误码注入目前只在 replay 档生效；mixed 档支持 real-time 整形与重尾扰动。

## 验收

- 逐流 header 的生效可对比两次请求的遥测 `replay.chunk.delay_ms`
- 故障注入后，Agent 应能观察到超时 / 断流 / 错误码，并验证其重试与降级逻辑
