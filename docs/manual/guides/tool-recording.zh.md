# E2B 工具请求录制与回放

<!-- 本文维护 E2B 工具录制的完整操作流程，同时作为 Web 静态帮助正文。 -->

本指南把发往真实 E2B 沙箱的请求和响应录制为 trace，再通过响应回放取回相同结果。LLM 录制保存模型请求和模型响应。Agent 实际执行的工具操作需要单独接入工具录制端点。

## 1. 准备真实沙箱

准备一个已分配且可访问的 E2B 沙箱，取得其 envd 根地址。以下配置中的 `http://127.0.0.1:49983` 需要替换成真实地址。

在项目根目录创建 `tool.toml`：

```toml
[gateway.transport]
listen_addr = "127.0.0.1:28652"

[[tool.protocol.targets]]
sandbox_url = "http://127.0.0.1:49983"
# 沙箱需要令牌时，取消下面的注释并设置对应环境变量。
# token_env = "E2B_ENVD_ACCESS_TOKEN"
```

构建并启动工具服务：

```bash
cargo build --release
./target/release/agent-cassette -c tool.toml tool
```

完整核心服务也提供相同工具端点，可以把 `tool.protocol.targets` 配置加入完整配置后启动核心服务。一个端口只能由一个服务监听。

以下命令在另一终端执行，需要 `curl` 和 `jq`。`CASSETTE_URL` 指向核心或工具服务地址，Web 管理端口不接收工具数据请求。

```bash
CASSETTE_URL=http://127.0.0.1:28652
```

## 2. 创建录制会话

```bash
SESSION=$(curl --fail-with-body -sS \
  "$CASSETTE_URL/internal/tool/sessions" \
  -H 'content-type: application/json' \
  -d '{"mode":"record"}')
TOOL_SESSION_ID=$(printf '%s' "$SESSION" | jq -r '.id')
TOOL_ENDPOINT=$(printf '%s' "$SESSION" | jq -r '.endpoint')
TRACE_ID=$(printf '%s' "$SESSION" | jq -r '.trace_id')
printf '%s\n' "$SESSION"
```

返回值包含 `id`、`endpoint` 和 `trace_id`。例如 `endpoint` 为 `/tool/<id>`。把原本发往 envd 的请求改发到这个端点前缀，保留原路径和查询参数。

## 3. 发送真实工具请求

下面读取真实沙箱中的 `/etc/hostname`，请先确认目标沙箱中该文件存在：

```bash
curl --fail-with-body -sS \
  "$CASSETTE_URL$TOOL_ENDPOINT/files?path=/etc/hostname"
```

如果用 Python E2B SDK 驱动 Agent，将会话端点作为 `sandbox_url`：

```python
from e2b import Sandbox

sandbox = Sandbox.connect(
    "替换为返回的会话 id",
    debug=True,
    sandbox_url="http://127.0.0.1:28652/tool/替换为返回的会话 id",
    http_version="1.1",
)
result = sandbox.commands.run("pwd")
print(result.stdout)
```

录制会话使用配置中的第一个沙箱目标。请求会在真实沙箱执行，响应内容和分块时间写入 trace。等待所有请求及响应流结束后，再关闭会话。

## 4. 关闭会话并确认产物

```bash
curl --fail-with-body -sS -X DELETE \
  "$CASSETTE_URL/internal/tool/sessions/$TOOL_SESSION_ID"
curl --fail-with-body -sS \
  "$CASSETTE_URL/internal/tool/traces/$TRACE_ID" | jq
```

确认返回的 `complete` 为 `true`，并检查调用数。trace 保存在 `tool.trace.root` 指定的目录，默认相对于运行目录为 `data/tool`。工具 trace 通过工具 API 查询，LLM 剧本通过控制台的“剧本管理”查看。

## 5. 回放相同请求

```bash
REPLAY=$(curl --fail-with-body -sS \
  "$CASSETTE_URL/internal/tool/sessions" \
  -H 'content-type: application/json' \
  -d "{\"mode\":\"replay\",\"trace_id\":\"$TRACE_ID\"}")
REPLAY_ENDPOINT=$(printf '%s' "$REPLAY" | jq -r '.endpoint')
REPLAY_ID=$(printf '%s' "$REPLAY" | jq -r '.id')

curl --fail-with-body -sS \
  "$CASSETTE_URL$REPLAY_ENDPOINT/files?path=/etc/hostname"

curl --fail-with-body -sS -X DELETE \
  "$CASSETTE_URL/internal/tool/sessions/$REPLAY_ID"
```

响应回放读取 trace，不访问真实沙箱。每个回放会话独立消费记录，相同请求按录制顺序匹配。要再次从头回放，创建新的回放会话。

## 常见问题

| 现象 | 检查方式 |
|---|---|
| 录制请求失败 | 确认真实 envd 地址可访问，令牌环境变量在服务进程中可读 |
| trace 为 `complete=false` | 确认响应全部接收完成，并通过 DELETE 关闭录制会话 |
| 创建回放会话返回 409 | trace 不完整，需要完成录制或重新录制 |
| 回放返回 404 | 确认请求方法、路径、参数和请求体与录制一致，并检查记录是否已消费 |
| 录制 LLM 后找不到工具记录 | 工具请求需要经过 `/tool/<id>/...`，仅修改 LLM base URL 不会接入工具录制 |

主动向真实沙箱重放操作的参数见 [E2B 工具 API](../api.zh.md#e2b-工具调用)。LLM 请求的流程见 [LLM 录制与回放](record-replay.zh.md)。
