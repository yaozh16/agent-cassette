# Agent Cassette 全链路操作手册（可复现演示）

> 目标：从零搭建环境，用**真实 LLM**（GLM-5.3）完整演示录制/回放、MCP 工具调用录/放、负载画像分析。
> 每个步骤都是可直接复制粘贴的命令，在 **Mac 终端** 执行。
> 前提：`MY_API_KEY` 已设置在 `~/.zprofile`（自建推理后端 `http://113.46.219.251:8080/v1`）。

---

## 0. 环境总览

```
Mac 终端
  └── colima VM (Ubuntu, Docker)
        ├── agent-cassette 容器（网关 :28652 + Web UI :8081）
        ├── 真实 LLM 上游（http://113.46.219.251:8080/v1，远程服务）
        ├── mcp-http-bridge 容器（MCP server HTTP 桥接 :3001，可选）
        └── actraild + actrailweb（AcTrail eBPF 观测 :18080）
```

---

## 1. 从零搭建环境

### 1.1 启动 AcTrail 基础设施

```bash
LIMA_HOME=~/.colima/_lima limactl shell colima -- \
  sudo sh -c 'nohup /usr/local/bin/actraild run --config /etc/actrail/actraild.conf > /tmp/actraild.log 2>&1 &'

LIMA_HOME=~/.colima/_lima limactl shell colima -- \
  sudo sh -c 'nohup actrailweb --config /etc/actrail/actraild.conf --addr 0.0.0.0 --port 18080 > /tmp/actrailweb.log 2>&1 &'

# 验证
LIMA_HOME=~/.colima/_lima limactl shell colima -- \
  bash -c 'sleep 2 && curl -s http://127.0.0.1:18080/api/traces | head -c 50'
# 应返回 {"traces":[]}
```

### 1.2 部署网关（注册真实 LLM 上游）

```bash
# 启动 agent-cassette 容器
docker run -d --name agent-cassette \
  -p 28652:28652 -p 8081:8081 \
  -v agent-cassette-data:/app/data \
  agent-cassette:dev

sleep 3
curl -s http://localhost:28652/healthz   # 应返回 ok

# 注册真实 LLM 上游（GLM-5.3 / DeepSeek / Qwen / Kimi 等模型均可用）
curl -s -X POST http://localhost:28652/internal/upstreams \
  -H 'content-type: application/json' \
  -d "{\"id\":\"real-llm\",\"name\":\"self-hosted\",\"kind\":\"openai_compatible\",
       \"base_url\":\"http://113.46.219.251:8080/v1\",\"default_model\":\"GLM-5.3\",
       \"credential\":{\"source\":\"managed\",\"value\":\"$MY_API_KEY\"},
       \"enabled\":true,\"make_default\":true}"

# 开启 AcTrail 偏好
curl -s -X PUT http://localhost:28652/internal/actrail-preference \
  -H 'content-type: application/json' \
  -d '{"enabled":true}'

# 验证真实 LLM 通了（通过网关调一次）
curl -s -m 60 -N http://localhost:28652/mode/record/sessions/llm-test/v1/chat/completions \
  -H "content-type: application/json" \
  -H "authorization: Bearer cassette-local" \
  -d '{"model":"GLM-5.3","messages":[{"role":"user","content":"What is 2+2?"}],"stream":true}' \
  | grep -o '"content":"[^"]*"' | tail -1
# 应返回真实推理结果（GLM-5.3 有思考阶段，最终输出 "4" 之类的回答）
```

---

## 2. 演示一：真实 LLM SWE-bench 任务（录/放/画像）

### 2.1 准备任务环境

```bash
# [VM] 创建 SWE-bench 任务（基于 Django #10097：URLValidator 字符验证 bug）
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c '
mkdir -p /tmp/swe-real
cat > /tmp/swe-real/validators.py << "EOF"
import re

class URLValidator:
    # BUG: This userinfo regex is too permissive.
    USERINFO = r"[a-zA-Z0-9._~!$&'"'"'()*+,;=<>\":]+"
    HOST = r"[a-zA-Z0-9](?:[a-zA-Z0-9-]*[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]*[a-zA-Z0-9])?)*\.[a-zA-Z]{2,63}"
    URL_RE = re.compile(
        r"^[a-zA-Z][a-zA-Z0-9+.-]*://"
        r"(?:" + USERINFO + r"@)?"
        + HOST +
        r"(?::[0-9]{1,5})?"
        r"(?:[/?#][^\s]*)?$"
    )
    @classmethod
    def validate(cls, url):
        if not cls.URL_RE.match(url):
            raise ValueError("Invalid URL: " + url)
        return True

def validate_url(url):
    return URLValidator.validate(url)
EOF

cat > /tmp/swe-real/test_validators.py << "EOF"
from validators import validate_url
def test_valid():
    for url in ["http://example.com", "http://user@example.com", "http://user:pass@example.com"]:
        assert validate_url(url), "Should be valid: " + url
def test_invalid():
    for url in ["http://us<er@example.com", "http://user>:pass@example.com"]:
        try:
            validate_url(url)
            assert False, "Should reject: " + url
        except ValueError:
            pass
if __name__ == "__main__":
    test_valid(); print("OK test_valid")
    try:
        test_invalid(); print("OK test_invalid")
    except AssertionError as e:
        print("FAIL test_invalid: " + str(e))
EOF

cp /tmp/swe-real/validators.py /tmp/swe-real/validators_buggy.py

# 确认 bug 存在
cd /tmp/swe-real && python3 test_validators.py
# 应显示: OK test_valid / FAIL test_invalid（bug 存在）
'
```

### 2.2 写真实 LLM agent 脚本

```bash
# 保存到 Mac，再 docker cp 到 VM（避免 shell 转义问题）
cat > /tmp/swe-real-llm.py << 'ENDAGENT'
#!/usr/bin/env python3
"""Real LLM agent: GLM-5.3 drives bash tool calls to fix SWE-bench bugs."""
import json, subprocess, sys, time, urllib.request

MODE = sys.argv[1] if len(sys.argv) > 1 else "record"
GW = "http://127.0.0.1:28652"
SESSION = "swe-llm-1"
MAX_TURNS = 15

TOOLS = [{"type": "function", "function": {
    "name": "bash",
    "description": "Execute a bash command to read code, fix bugs, or run tests",
    "parameters": {"type": "object", "properties": {
        "command": {"type": "string", "description": "The command to execute"}
    }, "required": ["command"]}
}}]

def llm(messages):
    if MODE == "record":
        url = f"{GW}/mode/record/sessions/{SESSION}/v1/chat/completions"
    else:
        url = f"{GW}/mode/replay/sessions/{SESSION}/instance-1/v1/chat/completions"
    body = json.dumps({"model": "GLM-5.3", "messages": messages, "tools": TOOLS, "stream": True}).encode()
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

print(f"=== Real LLM Agent ({MODE}) ===")
messages = [
    {"role": "system", "content": "You are a coding agent. Use the bash tool to read code, fix bugs, and run tests. Work in /tmp/swe-real/."},
    {"role": "user", "content": "Fix the bugs in /tmp/swe-real/validators.py so all tests in test_validators.py pass."}
]
start = time.time()
turn = 0
while turn < MAX_TURNS:
    turn += 1
    elapsed = time.time() - start
    print(f"[turn {turn}] ({elapsed:.1f}s) LLM...", flush=True)
    content, tool_calls = llm(messages)
    if not tool_calls:
        print(f"  final: {content[:120]}...")
        break
    for tc in tool_calls:
        cmd = json.loads(tc["function"]["arguments"]).get("command", "")
        print(f"  LLM -> bash: {cmd[:80]}...", flush=True)
        messages.append({"role": "assistant", "content": None, "tool_calls": [tc]})
        result = run_bash(cmd)
        print(f"  result: {result[:60]}...", flush=True)
        messages.append({"role": "tool", "tool_call_id": tc["id"], "content": result})
total = time.time() - start
print(f"\n=== Completed {turn} turns in {total:.1f}s ===")
r = subprocess.run("cd /tmp/swe-real && python3 test_validators.py", shell=True, capture_output=True, text=True)
print(f"Final tests:\n{r.stdout}")
ENDAGENT

# 复制到 VM
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c 'cat > /tmp/swe-real-llm.py && chmod +x /tmp/swe-real-llm.py' < /tmp/swe-real-llm.py
```

### 2.3 录制（真实 LLM + AcTrail 观测）

```bash
# 清旧磁带，运行录制
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c '
curl -s -X DELETE http://127.0.0.1:28652/internal/scripts/swe-llm-1 2>/dev/null
sudo actrailctl launch --name swe-llm-1 -- python3 /tmp/swe-real-llm.py record
'
# 预计 1-2 分钟（真实 GLM-5.3 推理），完成后 bug 真修好（OK test_invalid）
```

### 2.4 画像分析

```bash
# 捕获 AcTrail 行为
curl -s -X POST http://localhost:28652/internal/scripts/swe-llm-1/actrail-capture \
  -H 'content-type: application/json' -d '{"mode":"record", "trace_name":"swe-llm-1"}'

# 打开 Web UI：http://localhost:8081 → 磁带画像 → swe-llm-1
# 可看到三泳道（Agent/Tool/LLM）、时间归属、Tool 种类分析、LLM 逐轮明细
```

### 2.5 回放（recorded 时延模式，精确复现）

```bash
# 切换为 recorded 模式（LLM 响应时延与录制一致）
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c '
docker exec agent-cassette rm -f /app/data/control-state.json
docker exec agent-cassette sed -i "s/mode = \"direct\"/mode = \"recorded\"/" /app/config.toml
docker restart agent-cassette
sleep 3
'

# 重置代码，回放（杀掉所有上游依赖）
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c '
cp /tmp/swe-real/validators_buggy.py /tmp/swe-real/validators.py
sudo actrailctl launch --name swe-timed-replay -- python3 /tmp/swe-real-llm.py replay
'
# 预计 ~90s（与录制 89.4s 几乎一致），bug 真修好，测试全过
```

### 2.6 确定性验证（AcTrail 系统级观测）

```bash
# 捕获回放侧 AcTrail 行为
curl -s -X POST http://localhost:28652/internal/scripts/swe-llm-1/actrail-capture \
  -H 'content-type: application/json' -d '{"mode":"replay", "trace_name":"swe-timed-replay"}'

# 对比录/放系统观测（进程/文件/工具执行完全一致）
# 录制 trace (swe-llm-1) vs 回放 trace (swe-timed-replay)
# 预期结果：
#   进程事件: 105 = 105
#   工具 exec: 29 = 29
#   工具类型: python3×10, sh×10, cat×6, sed×1, head×1, tail×1（完全一致）
#   文件事件: 252 = 252
#   LLM 请求时刻: 0.1s, 6.1s = 0.1s, 6.1s（完全一致）
#   墙钟: 89.6s vs 89.9s（差 0.3s 系统调度抖动）

# Web UI 查看：http://localhost:8081 → 磁带画像 → swe-llm-1（录/放双泳道并排）
# AcTrail 查看：http://localhost:18080 → Traces → swe-llm-1 / swe-timed-replay
```

---

## 3. 演示二：真实 LLM MCP 工具调用（录/放）

### 3.1 写 MCP 真实 LLM agent 脚本

```bash
# [VM] 提取 agent-cassette 二进制
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c '
docker cp agent-cassette:/usr/local/bin/agent-cassette /tmp/ac
chmod +x /tmp/ac
'
```

MCP agent 脚本（LLM 驱动 5 个 MCP 工具：create_entities / create_relations / add_observations / search_nodes / read_graph），使用 stdio shim 包装 `@modelcontextprotocol/server-memory`。脚本较长，核心流程：

```python
# 简化示意
start_mcp()          # spawn: /tmp/ac mcp --mode record --session mcp-real-1 --api ... -- npx server-memory
messages = [system: "Build a knowledge graph...", user: "..."]
while not done:
    content, tool_calls = llm(messages)      # GLM-5.3 决策调哪个工具
    for tc in tool_calls:
        result = mcp_call("tools/call", tc)  # 经 stdio shim → 网关 → server-memory
        messages.append(tool result)          # 结果返回给 LLM 继续推理
```

### 3.2 录制 + 回放

```bash
# 录制（真实 GLM-5.3 + 真实 server-memory，AcTrail 观测）
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c '
curl -s -X DELETE http://127.0.0.1:28652/internal/scripts/mcp-real-1 2>/dev/null
sudo nohup actrailctl launch --name mcp-real-1 -- \
  python3 /tmp/mcp-real-llm.py record > /tmp/mcp-record.log 2>&1 &
# 等待自然完成（~3 分钟，LLM 自主决定何时结束）
# 检查: tail -5 /tmp/mcp-record.log
'

# 回放（零上游依赖：无 LLM、无 server-memory）
LIMA_HOME=~/.colima/_lima limactl shell colima -- \
  python3 /tmp/mcp-real-llm.py replay
# 预期结果：轮数、工具调用序列、最终回答与录制完全一致
```

---

## 4. Web UI 展示要点

打开 **http://localhost:8081**，依次展示：

| 页面 | 展示内容 |
|---|---|
| **剧本管理** | 磁带列表（swe-llm-1 / mcp-real-1），每行有「画像」按钮和 AcTrail 开关 |
| **磁带画像** | 三泳道时间线（绿=Agent 工作，蓝=Tool，红=LLM），录/放双带并排对比，时间归属，Tool 种类分析，LLM 逐轮明细 |
| **遥测** | replay.match 事件（tier=cursor/sequential/retry/resync；sequential = 内容漂移容忍的顺序推进，全 cursor/sequential = 序列确定） |
| **Upstream 管理** | 真实 LLM 上游（GLM-5.3 @ self-hosted） |

打开 **http://localhost:18080**（AcTrail Web），展示：

| 页面 | 展示内容 |
|---|---|
| **Traces** | 录制 trace 和回放 trace 并排点击查看 |
| **Trace 详情** | 进程树（29 个 exec 完全一致）、Timeline（LLM 请求时刻一致）、Semantic Actions |
| **Waterfall** | 泳道图对比录/放行为 |

---

## 5. 确定性验证清单

| 维度 | 验证方法 | 预期结果 |
|---|---|---|
| **内容** | 回放响应与录制逐 chunk 一致 | tool_calls 参数逐字节一致 |
| **序列** | 轮次和工具调用顺序 | 完全一致（SWE 9/9, MCP 10/10） |
| **漂移容忍** | 任务含 `ls -la` 等非确定输出（时间戳） | 锁带回放仍全链走完（tier=sequential），不死循环、不 miss |
| **行为** | 代码修改和测试结果 | bug 同样修好，测试全过 |
| **系统观测** | AcTrail 进程/文件/网络事件 | 105 进程事件=105, 252 文件事件=252 |
| **时延** | recorded 模式回放墙钟 | 89.6s vs 89.9s（差 0.3s 调度抖动） |
| **上游依赖** | 回放时杀掉 LLM API 和 MCP server | 零依赖，全部从磁带 |
| **可重复** | 跑多次回放 | 每次结果一样（磁带只读） |

---

## 6. 已知注意事项

| 事项 | 说明 |
|---|---|
| **代码内容一致性** | 锁带回放已容忍内容漂移：`ls -la` 时间戳等易变输出不再导致 miss/死循环（tier=sequential 顺序推进）；但增量式修改（sed/patch）依赖起始文件状态，回放前恢复录制时的代码文件才能保证最终行为确定 |
| **真实 LLM 延迟** | GLM-5.3 每轮思考 5-30 秒，录制预计 1-3 分钟/任务；回放用 `recorded` 模式可精确保留时延 |
| **LLM 思考占比** | 真实 LLM 思考占 99% 以上时间，Tool 执行不到 1%（画像中 LLM 条几乎满，这是真实分布） |
| **MCP 会话管理** | 回放时 stdio shim 不再 spawn 真实 server（`--mode replay` 没有 `--` 后面的命令） |
| **mcp-proxy 会话** | 使用 MCP HTTP 传输时，重启 mcp-proxy 后需重新注册上游 |
| **shaping 模式切换** | `recorded` 模式需删 ControlState + 改 config.toml + 重启网关才生效 |
| **provider 进程** | Docker 容器跑进程比 `limactl shell` 里的 nohup 可靠得多 |
