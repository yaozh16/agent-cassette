# 故障排查

## 速查表

| 症状 | 最可能原因 | 解法 |
|---|---|---|
| 启动报 `Io(Os { code: 2, ... NotFound ... "No such file or directory" })` | 默认配置路径 `config.toml` 不存在（仓库只带 `config.example.toml` 模板） | `cp config.example.toml config.toml` 并填写 `CHANGE_ME` 必填字段；或启动时显式传路径 `./target/release/agent-cassette /path/to/config.toml` |
| 启动报 `env xxx not set` | `proxy.provider.api_key_env` 对应环境变量未设置 | `export <该变量>=...` 后重启 |
| 回放返回 `502 no script node matched` | 剧本不存在 / 请求内容不匹配 / 组候选集未包含 | 检查 `data/scripts/`；确认请求以剧本内容开头；检查组 `candidates`；重启 |
| 访问 `/groups/xxx/...` 返回 `404` | 服务组不存在 / 已删除 / 模式未启用 | 查 `GET /internal/groups`；调整 `mode_enable` |
| 改了剧本文件但不生效 | 回放侧缓存未刷新 | 重启服务 |
| 录制后没有剧本产出 | 未走 record 路径 | 使用 `/mode/record/...` 或 `/groups/<id>/record/...`；检查 `x-session-id` |
| 转发返回 `502` | Provider 不可达 / Key 错误 / model 名错误 | 检查网络、`api_base`、环境变量、model |
| 请求被 `400 rate limited` | 令牌桶限流生效 | 调大 `rate_per_sec` / `burst` 或关闭 `enabled` |
| 端口被占用 | 默认 `127.0.0.1:8080` 冲突 | 改 `gateway.transport.listen_addr` |
| 遥测文件迟迟不更新 | `flush_interval_ms` 太大 / 路径不可写 | 调小刷盘间隔；确认 `export_path` 可写 |
| mixed 模式下断流 / 错误码不生效 | 该类故障只在 replay 档生效 | 使用 `mode=replay` |
| 回放节奏与录制不一致 | 整形档位不是 `recorded` | 切 `shaping.mode=recorded` |

## 常见问题详解

### 启动失败：env 未设置

错误信息形如 `env DASHSCOPE_API_KEY not set`。这是启动时读取 Provider Key 失败（Key 不写入配置文件，只从环境变量读取）：

```bash
export DASHSCOPE_API_KEY=your_key
./target/release/agent-cassette config.toml
```

### 回放无匹配

回放匹配基于请求内容前缀（默认 prefix 策略）。检查：

1. 剧本存在：`ls data/scripts/<id>/`
2. 请求消息内容以录制时的内容开头（多轮对话后续追加消息不影响）
3. 手工放置的剧本已重启（启动时重建索引）

若需要更宽松 / 更严格的匹配，改 `replay.matcher.strategy`（`prefix` / `max_match` / `exact` / `structured`）。

### 剧本改动不生效

同 id 的剧本文件被修改 / 新增版本后，运行中的回放缓存可能仍是旧内容。**重启服务**即可（启动时按文件重建索引与缓存）。

### 录制没有产出

确认走的是 record 路径（`/mode/record/...` 或 `/groups/<id>/record/...`）；请求携带 `x-session-id` 便于识别剧本 id。录制完成后可查 `data/scripts/<id>/v1.json`，或从遥测搜 `script_produced`。

### Provider 转发失败

`502` 由代理转发失败产生。依次排查：`api_base` 可达性（`curl` 直连）、API Key 有效性、`model` 是否被后端支持、请求是否命中 provider 协议（OpenAI 兼容 or `anthropic`）。

### 限流误触发

限流只作用于转发路径。若回放也被限流，检查是否误开了 `proxy.governance.enabled`；阈值过低时调大 `rate_per_sec` 与 `burst`。

### 定时精度疑问

框架自身定时误差可用 `GET /internal/calibration` 量化；若回放节奏与录制偏差大，确认整形档位为 `recorded`（direct / model 档本来就会改变节奏）。
