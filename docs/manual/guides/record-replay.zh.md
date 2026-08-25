# 录制与回放

目标：把一次真实 LLM 请求录制成剧本，并在离线情况下确定性回放。

## 前置

服务已按 [快速开始](../quickstart.zh.md) 启动（`config.toml`，provider key 已设置）。

## 1. 录制

录制路径 `/mode/record/sessions/<session>/...`（默认组）转发真实后端并自动录制；**URL 中的 session 就是剧本 id**（Agent 零侵入，只需配置带 session 的 base_url）。示例：

```bash
curl -N http://127.0.0.1:8080/mode/record/sessions/demo-001/v1/chat/completions \
  -H 'content-type: application/json' \
  -d '{"model":"model-id","messages":[{"role":"user","content":"用一句话介绍你自己"}],"stream":true}'
```

响应结束后检查产物：

```bash
cat data/scripts/demo-001/v1.meta.json
```

剧本的 `match_key` 默认是 **prefix**（消息内容拼接）；`chunks[].ts_ms` 记录了逐 chunk 的真实到达时间，供 `recorded` 档保真回放。TPOT 使用 Provider usage 中的输出 token 数计算；Provider 不提供可靠 usage 时记录为不可用，而不是用 chunk 数代替 token 数。

## 2. 版本管理

同一 `x-session-id` 再次录制会生成 `v2.json`，回放始终取最新版本：

```bash
curl -N http://127.0.0.1:8080/mode/record/sessions/demo-001/v1/chat/completions \
  -H 'content-type: application/json' \
  -d '{"model":"model-id","messages":[{"role":"user","content":"用一句话介绍你自己"}],"stream":true}'
ls data/scripts/demo-001/   # v1.meta.json / v1.nodes.jsonl（再次录制追加节点）
```

## 3. 回放

回放路径 `/mode/replay/...`，重发相同请求体，此时响应来自本地剧本，不访问真实后端：

```bash
curl -N http://127.0.0.1:8080/mode/replay/v1/chat/completions \
  -H 'content-type: application/json' -H 'x-session-id: demo-001' \
  -d '{"model":"model-id","messages":[{"role":"user","content":"用一句话介绍你自己"}],"stream":true}'
```

若返回 `502 no script node matched`：检查剧本是否已落盘、请求内容是否以录制内容开头（prefix 匹配）、是否忘记重启（手工放置的剧本见下）。

## 3.5 服务组回放（可选）

```bash
curl -X POST http://127.0.0.1:8080/internal/groups \
  -H 'content-type: application/json' -d '{"id": "demo"}'
curl -N http://127.0.0.1:8080/groups/demo/replay/v1/chat/completions \
  -H 'content-type: application/json' \
  -d '{"model":"model-id","messages":[{"role":"user","content":"用一句话介绍你自己"}],"stream":true}'
```

组创建时复制全局剧本集，因此刚创建的组即可回放已录制的剧本；组级行为通过 `/internal/groups/demo/policy` 独立调整。

## 4. 保真回放（recorded 档）

想按录制时的真实节奏回放，把（默认组或组级）策略的 `shaping.mode` 切到 `recorded`；响应内容与时间戳均来自 `v1.nodes.jsonl` 的录制数据。

## 5. 手工制作剧本

不需要真实请求也能造剧本：手写 `v1.meta.json` 与 `v1.nodes.jsonl` 放入 `data/scripts/<id>/`（格式见 [API 参考](../api.zh.md#剧本文件格式)），然后**重启服务**（启动时重建索引；运行期缓存不会自动刷新）。

多分支场景可在 `nodes` 里放多个节点：用不同的 `match_key` 区分请求。回放由节点自身的类型决定匹配语义；多个节点同时命中时依次选择 exact、最长 prefix、structured 最高分。`weight` 字段为预留扩展，当前不参与选择。

## 6. 匹配键

自动录制生成 `prefix` 节点，适合多轮追加内容的对话。手工剧本可以为节点选择 `exact`（内容签名完全一致）或 `structured`（model / 首条 role / 前缀组合）匹配键。匹配键是节点数据，不是 Replay 的全局配置。

## 7. 跨 Provider 复用

剧本可在 openai / anthropic / custom 格式间导入导出。真实转发或 replay probe 可在 Upstream 管理中切换默认连接，也可用 `<upstream-id>/<model-id>` 明确选择已注册连接；纯 replay 不访问 Upstream。

## 验收

- 录制时遥测出现 `trajectory_recorded` / `script_produced`（见 [观测](../api.zh.md#遥测事件)）
- 回放两次相同请求，`edge.request` / `replay.match` 事件一致，输出内容相同
