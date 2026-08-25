# 故障排查

## 速查表

| 症状 | 最可能原因 | 解法 |
|---|---|---|
| 启动报“config file not found...Generated a template from schema defaults” | 默认配置路径 `config.toml` 不存在 | 程序已自动从 schema 默认值生成模板（标注 `# default` / `# required`）；填写 `# required` 的 `CHANGE_ME` 字段后重启，或启动时显式传路径 |
| 启动报凭据环境变量未设置 | 首启候选或已注册 Upstream 引用的环境变量不存在 | 设置对应环境变量；已启动时也可在 Web 的 Upstream 管理中改用其他引用或托管 Key |
| 回放返回 `502 no script node matched` | 剧本不存在 / 请求内容不匹配 / 组候选集未包含 | 检查 `data/scripts/`；确认请求以剧本内容开头；检查组 `candidates`；重启 |
| 访问 `/groups/xxx/...` 返回 `404` | 服务组不存在 / 已删除 / 模式未启用 | 查 `GET /internal/groups`；调整 `mode_enable` |
| 改了剧本文件但不生效 | 回放侧缓存未刷新 | 重启服务 |
| 录制后没有剧本产出 | 未走 record 路径 | 使用 `/mode/record/...` 或 `/groups/<id>/record/...`；检查 `x-session-id` |
| 转发返回 `502` | Upstream 不可达 / Key 失效 / 请求 model 无法解析 | 在 Web 的 Upstream 管理中执行“测试连接”，检查模型目录与默认连接 |
| 请求被 `400 rate limited` | 令牌桶限流生效 | 调大 `rate_per_sec` / `burst` 或关闭 `enabled` |
| 端口被占用 | 默认 `127.0.0.1:8080` 冲突 | 改 `gateway.transport.listen_addr` |
| 遥测文件迟迟不更新 | `flush_interval_ms` 太大 / 路径不可写 | 调小刷盘间隔；确认 `export_path` 可写 |
| mixed 模式下断流 / 错误码不生效 | 该类故障只在 replay 档生效 | 使用 `mode=replay` |
| 回放节奏与录制不一致 | 整形档位不是 `recorded` | 切 `shaping.mode=recorded` |

## 常见问题详解

### 启动失败：env 未设置

错误信息会包含缺失的环境变量名。这是启动候选 Upstream 在真实模型探测前无法解析凭据：

```bash
export PROVIDER_API_KEY=your_key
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

`502` 由连接解析或代理转发失败产生。先在 Web 的 Upstream 管理中点击“测试连接”；测试会由后端携带真实凭据读取模型目录。再检查请求 model：可使用唯一的裸 model id，或用 `<upstream-id>/<model-id>` 明确选择连接。

### 限流误触发

限流只作用于转发路径。若回放也被限流，检查是否误开了 `proxy.governance.enabled`；阈值过低时调大 `rate_per_sec` 与 `burst`。

### 定时精度疑问

框架自身定时误差可用 `GET /internal/calibration` 量化；若回放节奏与录制偏差大，确认整形档位为 `recorded`（direct / model 档本来就会改变节奏）。
