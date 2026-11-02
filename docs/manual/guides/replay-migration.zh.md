# 回放迁移：无 LLM 环境离线验证

目标：把已经录好的磁带迁移到一个**没有任何 LLM 可用**的环境，离线验证回放能力。

回放是零上游依赖的：不需要注册 upstream、不需要 API key、不访问任何真实后端。以下全部步骤实测于一个空 upstream 目录的全新部署：锁带回放全链走完、行为与录制一致、多次运行结果相同。

## 0. 迁移物清单

| 迁移物 | 说明 | 参考大小 |
|---|---|---|
| agent-cassette 镜像 | 源环境 `docker save` 导出，目标环境 `docker load` 导入；或源码在目标环境自建 | ~200 MB |
| 磁带导出 JSON | 每盘一个文件（`{format_version, model, provider, script}` 标准格式），经导出/导入 API 生成 | 9 节点 SWE 磁带 ~90 KB |
| 任务环境文件 | SWE 类行为验证需要：**录制时同版本**的起始源文件 + 测试文件 | — |
| 验证 agent 脚本 | replay 模式驱动工具执行（[§4.2](#42-运行验证-agent) 内嵌完整脚本） | — |

注意：镜像架构必须与目标环境匹配（本仓库在 Apple Silicon 上默认构建 `linux/arm64`；amd64 目标需 `docker build --platform linux/amd64` 重新构建）。

## 1. 源环境：导出磁带

```bash
curl -s 'http://localhost:8080/internal/scripts/<tape-id>/export?provider=openai' -o <tape-id>.json

# 校验节点数与源一致
python3 -c "import json; v=json.load(open('<tape-id>.json')); \
  print(v['script']['meta']['id'], v['script']['meta']['node_count'])"
```

## 2. 目标环境：部署网关（无需 LLM）

镜像内置 replay-only 配置（auth 关闭、replay 模式启用、空 upstream 目录），开箱即用：

```bash
# 源环境导出镜像
docker save agent-cassette:dev -o agent-cassette.tar

# 目标环境导入并启动
docker load -i agent-cassette.tar
docker run -d --name agent-cassette -p 8080:8080 -v agent-cassette-data:/app/data agent-cassette:dev
sleep 3

curl -s http://localhost:8080/healthz        # -> ok
curl -s http://localhost:8080/internal/upstreams   # -> []（回放不需要任何 upstream）
```

裸机替代（目标环境有 Rust 工具链时）：源码 `cargo build --release`，`cp config.example.toml config.toml`，`./target/release/agent-cassette config.toml`。

## 3. 目标环境：导入磁带

```bash
curl -s -X POST http://localhost:8080/internal/scripts \
  -H 'content-type: application/json' --data-binary @<tape-id>.json

curl -s http://localhost:8080/internal/scripts   # 确认磁带出现，node_count 一致
```

批量替代（整目录迁移）：直接拷贝 `data/scripts/<tape-id>/` 目录（`v1.meta.json` + `v1.nodes.jsonl`）后重启进程，存储层即识别。

## 4. 离线验证回放

以漂移验证磁带 `swe-drift-1`（9 节点，首轮工具含 `ls -la` 时间戳输出）为例；换成你自己的磁带时，任务环境换成对应任务的录制起始文件。

### 4.1 准备任务环境

SWE 类任务的回放会**真实执行**工具调用（读文件、写文件、跑测试）。恢复与录制时同版本的起始文件（本例的 Django #10097 任务文件见 [demo 指南 §2.1](../demo-guide.zh.md#21-准备任务环境)，把 `validators_buggy.py` 复制为 `validators.py`，先跑一遍确认 bug 存在）。

增量式修改（sed/patch 类）依赖起始文件状态：匹配层已容忍 `ls -la` 时间戳等易变内容漂移（tier=sequential 顺序推进，不 miss、不死循环），但**最终行为**要和录制一致，起始文件必须字节级复原。

### 4.2 运行验证 agent

保存为 `verify-replay.py`（`GW` / `TAPE` / `INSTANCE` 可用环境变量覆盖）：

```python
#!/usr/bin/env python3
"""Replay verification agent: drives tool execution from the tape (no LLM)."""
import json, os, subprocess, sys, time, urllib.request

MODE = sys.argv[1] if len(sys.argv) > 1 else "replay"
GW = os.environ.get("CASSETTE_GW", "http://127.0.0.1:8080")
SESSION = os.environ.get("CASSETTE_TAPE", "swe-drift-1")
INSTANCE = os.environ.get("CASSETTE_INSTANCE", "instance-1")
MAX_TURNS = 15

TOOLS = [{"type": "function", "function": {
    "name": "bash",
    "description": "Execute a bash command to read code, fix bugs, or run tests",
    "parameters": {"type": "object", "properties": {
        "command": {"type": "string", "description": "The command to execute"}
    }, "required": ["command"]}
}}]

def llm(messages):
    url = f"{GW}/mode/replay/sessions/{SESSION}/{INSTANCE}/v1/chat/completions"
    body = json.dumps({"model": "GLM-5.3", "messages": messages,
                       "tools": TOOLS, "stream": True}).encode()
    req = urllib.request.Request(url, data=body, headers={
        "content-type": "application/json", "authorization": "Bearer cassette-local",
        "accept": "text/event-stream"})
    with urllib.request.urlopen(req, timeout=300) as resp:
        content, tool_calls = "", []
        for line in resp:
            line = line.decode().strip()
            if line.startswith("data: ") and line != "data: [DONE]":
                try:
                    chunk = json.loads(line[6:])
                    delta = chunk.get("choices", [{}])[0].get("delta", {})
                    content += delta.get("content", "") or ""
                    for tc in delta.get("tool_calls", []):
                        tc_id = tc.get("id", "")
                        if tc_id:
                            tool_calls.append({"id": tc_id, "type": "function",
                                             "function": {"name": "", "arguments": ""}})
                        if not tool_calls:
                            continue
                        target = tool_calls[-1]
                        if tc.get("function", {}).get("name"):
                            target["function"]["name"] = tc["function"]["name"]
                        target["function"]["arguments"] += tc.get("function", {}).get("arguments", "")
                except: pass
        return content, [tc for tc in tool_calls if tc["function"]["name"]]

def run_bash(cmd):
    r = subprocess.run(cmd, shell=True, capture_output=True, text=True, timeout=60)
    return (r.stdout + r.stderr).strip()[:3000]

print(f"=== Replay verification ({SESSION} @ {GW}) ===")
messages = [
    {"role": "system", "content": "You are a coding agent. Use the bash tool to read code, fix bugs, and run tests. Work in /tmp/swe-real/."},
    {"role": "user", "content": "First run `ls -la /tmp/swe-real/` to see the directory. Then read /tmp/swe-real/validators.py with cat, fix the bugs in it so /tmp/swe-real/test_validators.py passes, and run the tests with python3 to confirm."}
]
# 注意：首轮请求内容必须与录制时一致（节点 0 的 key 是它的前缀）；
# 换磁带时同步替换 system/user 内容。
seen_cmds = []
turn = 0
while turn < MAX_TURNS:
    turn += 1
    print(f"[turn {turn}] LLM...", flush=True)
    content, tool_calls = llm(messages)
    if not tool_calls:
        print(f"  final: {content[:120]}...")
        break
    for tc in tool_calls:
        cmd = json.loads(tc["function"]["arguments"]).get("command", "")
        seen_cmds.append(cmd)
        print(f"  LLM -> bash: {cmd[:80]}", flush=True)
        messages.append({"role": "assistant", "content": None, "tool_calls": [tc]})
        result = run_bash(cmd)
        messages.append({"role": "tool", "tool_call_id": tc["id"], "content": result})

print("Command sequence:")
for i, c in enumerate(seen_cmds, 1):
    print(f"  {i}. {c}")
r = subprocess.run("cd /tmp/swe-real && python3 test_validators.py",
                    shell=True, capture_output=True, text=True)
print(f"Final tests:\n{r.stdout}")
```

```bash
python3 verify-replay.py replay
# 预期：9 轮全部返回录制的工具调用，最终 OK test_valid / OK test_invalid（bug 被回放修好）
```

### 4.3 遥测校验

```bash
curl -s 'http://localhost:8080/internal/telemetry?limit=5000' | python3 -c "
import json,sys
events=json.load(sys.stdin)
locked=[e for e in events if e['kind']=='replay.match' and e['detail'].get('mode')=='locked']
tiers=[e['detail']['tier'] for e in reversed(locked)]
print('turns:', len(tiers), 'tiers:', tiers)"
# 预期：['cursor', 'sequential', ..., 'sequential']
#   首轮 cursor（基础提示词精确命中）+ 后续全 sequential（ls -la 时间戳漂移容忍推进）
#   全链走完、零 resync（不死循环）、零 miss（不 502）
```

### 4.4 行为与可重复性

```bash
# 重置起始文件后再跑，预期每次结果完全一致（磁带只读）
cd /tmp/swe-real && cp validators_buggy.py validators.py
python3 verify-replay.py replay
```

### 4.5 （可选）时延对齐

时延档是**运行时策略**（ControlState / config），不在磁带里——迁移后全新部署默认 `direct` 档（LLM 侧不带录制时延）。对齐墙钟用运行时策略免重启切换：

```bash
curl -s http://localhost:8080/internal/policy | python3 -c "
import json,sys; p=json.load(sys.stdin); p['shaping']['mode']='recorded'; print(json.dumps(p))" \
  | curl -s -X PUT http://localhost:8080/internal/policy -H 'content-type: application/json' --data-binary @-
```

或改配置后重启：删 `data/control-state.json` → `config.toml` 的 `[replay.shaping] mode = "recorded"` → 重启进程（持久化的 ControlState 会覆盖 config，改 config 前必须先删）。

实测参考：同一 MCP 磁带 direct 档回放 36.6s，切 recorded 后 98.1s，与录制墙钟 97.1s 对齐；磁带的逐 chunk 时间戳数据经导出/导入迁移无损（逐字段比对一致）。

## 5. 已知边界

| 边界 | 说明 |
|---|---|
| 增量任务起始一致性 | 匹配层容忍易变内容漂移，但 sed/patch 类工具的最终行为依赖起始文件；保证行为一致需字节级复原（[§4.1](#41-准备任务环境)） |
| Exact 键磁带 | 精确键磁带的未命中请求直接 502（不被 sequential 吞），属预期行为 |
| 并发验证 | 多实例并发回放同一磁带时，每个验证进程用不同 `INSTANCE`（URL `/sessions/{tape}/{instance}/`），互不踩 |
| 首轮请求内容 | 节点 0 的 key 是录制时首轮请求的前缀；换磁带时验证脚本的 system/user 内容必须同步替换 |
