# 观测与校准

目标：用遥测还原一次请求的完整轨迹，并验证回放保真度。

## 配置

```toml
[telemetry]
export_path = "data/telemetry.ndjson"
buffer_capacity = 1024
flush_interval_ms = 50
```

所有事件追加写入 NDJSON（结构见 [API 参考](../api.zh.md#遥测事件)）。

## 按请求关联

一次请求会产生多个事件，`request_id` 相同：

```bash
grep '"request_id":"<request_id>"' data/telemetry.ndjson
```

或按会话聚合：

```bash
jq -r 'select(.session_id=="demo-001") | [.ts_us, .group, .container, .kind, (.detail|tostring)] | @tsv' data/telemetry.ndjson
```

事件带 `group` 字段（默认组为 `default`），多组实验可按组聚合对比：

```bash
jq -r 'select(.kind=="replay.chunk") | [.group, .detail.chunk_index, .detail.delay_ms] | @tsv' data/telemetry.ndjson | sort | uniq -c
```

典型事件序列（回放档）：

```text
gateway edge.request   mode=replay
replay  replay.match   script=demo-001 node=0
replay  replay.chunk   chunk_index=0 delay_ms=50
replay  replay.chunk   chunk_index=1 delay_ms=20
...
```

## 轨迹还原

把 `replay.chunk` 按 `chunk_index` 排序并拼接 `detail.delay_ms`，即可还原"哪个时刻吐了哪个 chunk"；结合 `edge.request` 与 `replay.match` 可复现完整调用链。故障场景会额外出现 `replay.reset` 或 `edge.error`。

## 自校准

`GET /internal/calibration` 测量框架自身定时精度（50 次 1ms 间隔样本的误差分布）：

```bash
curl http://127.0.0.1:28652/internal/calibration
```

```json
{"samples": 50, "mean_error_ms": 0.31, "p99_error_ms": 1.02, "max_error_ms": 1.31}
```

release 构建下实测单流逐 chunk 定时误差 p99 ≈ 1.7ms（目标间隔 5ms）、100 并发下 p99 ≈ 5ms。

## 保真度（漂移）

`recorded` 档按录制时间戳回放；对照录制 `chunks[].ts_ms` 与遥测 `replay.chunk.delay_ms` 累计值，可得到漂移报告（`mean_drift_ms` / `max_drift_ms`）。e2e 已验证 recorded 档漂移很小（见 `recorded_shaping_drift_is_small` 用例）。

## 性能基准

仓库提供一键基准脚本：

```bash
python3 scripts/overhead_bench.py
```

覆盖：端到端框架开销、定时精度、100K 前缀匹配、并发吞吐、千剧本并发。当前实测指标见 [README](../../../README.zh-CN.md)。
