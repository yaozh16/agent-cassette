# 快速开始

目标：5 分钟内启动 AgentCassette，录制一次真实请求，再把它回放出来。

## 前置条件

- Rust 工具链（`cargo build --release` 可用）
- 一个可访问的 LLM 后端和 API Key。示例配置内置自建 dashscope 后端（`api_base` + `DASHSCOPE_API_KEY`），也可换成其它 OpenAI 兼容后端，见 [配置参考](configuration.zh.md)

## 第 1 步：构建

```bash
cargo build --release
```

## 第 2 步：准备配置

直接启动即可：若 `config.toml` 不存在，程序会自动从配置 schema 的默认值生成一份模板并提示位置（行尾标注 `# default` 为默认值、`# required` 为必填字段）。也可手动准备：

```bash
cp config.example.toml config.toml
export DASHSCOPE_API_KEY=your_key   # 与 config.toml 中 proxy.provider.api_key_env 对应
```

必填字段（`# required`）为 `CHANGE_ME` 占位，启动前需填写：

- `gateway.transport.listen_addr`（如 `127.0.0.1:8080`）
- `proxy.provider.*`（`provider` / `model` / `api_base` / `api_key_env`；可直接使用内置 dashscope 预设：`dashscope` / `GLM-5.2` / `http://113.46.219.251:8080/v1` / `DASHSCOPE_API_KEY`）
- `script_store.root`（如 `data/scripts`）
- `telemetry.export_path`（如 `data/telemetry.ndjson`）

> 启动命令**不带参数时默认读取 `config.toml`**（见下一步）；缺失时会自动生成模板，填写必填字段后重启即可。

## 第 3 步：启动

```bash
./target/release/agent-cassette config.toml
# 或省略参数（默认读 config.toml）：./target/release/agent-cassette
```

另开终端验证：

```bash
curl http://127.0.0.1:8080/healthz
# 期望输出：ok
```

## 第 4 步：录制一次请求

模式是路径的一部分，录制走 `/mode/record/sessions/<session>/...`（转发真实后端并录制），**URL 里的 session 就是剧本 id**：

```bash
curl -N http://127.0.0.1:8080/mode/record/sessions/demo-001/v1/chat/completions \
  -H 'content-type: application/json' \
  -d '{
    "model": "GLM-5.2",
    "messages": [{"role": "user", "content": "用一句话介绍你自己"}],
    "stream": true
  }'
```

响应结束后检查剧本是否落盘：

```bash
ls data/scripts/demo-001/
# 期望看到：v1.meta.json 与 v1.nodes.jsonl
```

## 第 5 步：回放

回放路径 `/mode/replay/...`，重发**完全相同的请求**，此时不再访问真实后端，返回内容来自录制剧本：

```bash
curl -N http://127.0.0.1:8080/mode/replay/v1/chat/completions \
  -H 'content-type: application/json' \
  -H 'x-session-id: demo-001' \
  -d '{
    "model": "GLM-5.2",
    "messages": [{"role": "user", "content": "用一句话介绍你自己"}],
    "stream": true
  }'
```

回放匹配基于消息内容前缀（默认 prefix 策略），因此请求体需要以录制时的内容开头；你可以在请求头里加 `x-mockllm-ttft-ms` / `x-mockllm-tpot-ms` 逐流覆盖整形节奏。

### 多组并行（可选）

创建一个服务组（默认复制全局剧本集），Agent 绑定组端点后即可按组隔离调参：

```bash
curl -X POST http://127.0.0.1:8080/internal/groups \
  -H 'content-type: application/json' -d '{"id": "demo"}'
# 之后 Agent 访问：/groups/demo/replay/v1/chat/completions
```

## 完成

你已经走完 录制 → 制作 → 回放 的闭环。下一步：

- 想理解这些机制：[核心概念](concepts.zh.md)
- 想精细控制回放节奏与故障：[整形与故障注入](guides/shaping-faults.zh.md)
- 想对接 Agent / 解析遥测：[API 参考](api.zh.md)
