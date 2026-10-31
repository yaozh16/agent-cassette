# AgentCassette 全链路操作手册（可复现演示）

> 目标：从零搭建环境，完整演示 LLM 录制/回放、MCP 工具调用录制/回放、负载画像分析。
> 每个步骤都是可直接复制粘贴的命令，在 **Mac 终端** 执行。
> 涉及 VM 内操作的会标注 `[VM]`（需先 `colima ssh` 进入）。

---

## 0. 环境总览

```
Mac 终端
  └── colima VM (Ubuntu, Docker)
        ├── agent-cassette 容器（网关 :8080 + Web UI :8081）
        ├── llm-provider 容器（模拟 LLM 上游 :9100）
        ├── mcp-http-bridge 容器（MCP server HTTP 桥接 :3001，可选）
        └── actraild + actrailweb（AcTrail 观测 :18080）
```

---

## 1. 从零搭建环境

### 1.1 启动 AcTrail 基础设施

```bash
# [VM] 启动 actraild（eBPF 观测 daemon）
LIMA_HOME=~/.colima/_lima limactl shell colima -- \
  sudo sh -c 'nohup /usr/local/bin/actraild run --config /etc/actrail/actraild.conf > /tmp/actraild.log 2>&1 &'

# [VM] 启动 actrailweb（REST API）
LIMA_HOME=~/.colima/_lima limactl shell colima -- \
  sudo sh -c 'nohup actrailweb --config /etc/actrail/actraild.conf --addr 0.0.0.0 --port 18080 > /tmp/actrailweb.log 2>&1 &'

# 验证
LIMA_HOME=~/.colima/_lima limactl shell colima -- \
  bash -c 'sleep 2 && curl -s http://127.0.0.1:18080/api/traces | head -c 50'
# 应返回 {"traces":[]}
```

### 1.2 启动 LLM Provider

```bash
# 写 provider 脚本到 VM（模拟 OpenAI 兼容上游）
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c 'cat > /tmp/provider.py << "PYEOF"
#!/usr/bin/env python3
import json, time
from http.server import BaseHTTPRequestHandler, HTTPServer

class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        if "models" in self.path:
            payload = json.dumps({"data": [{"id": "GLM-5.3"}]})
            self.send_response(200)
            self.send_header("content-type", "application/json")
            self.send_header("content-length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload.encode())

    def do_POST(self):
        length = int(self.headers.get("content-length", 0))
        body = json.loads(self.rfile.read(length) or b"{}")
        model = body.get("model", "GLM-5.3")
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.end_headers()
        for word in ["好的", "，", "这是", "demo", "流式", "响应", "。"]:
            chunk = {"id": "demo", "object": "chat.completion.chunk", "created": 1,
                     "model": model,
                     "choices": [{"index": 0, "delta": {"content": word}, "finish_reason": None}]}
            self.wfile.write(f"data: {json.dumps(chunk, ensure_ascii=False)}\n\n".encode())
            self.wfile.flush()
            time.sleep(0.05)
        tail = {"id": "demo", "object": "chat.completion.chunk", "created": 1,
                "model": model,
                "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]}
        self.wfile.write(f"data: {json.dumps(tail)}\n\ndata: [DONE]\n\n".encode())
        self.wfile.flush()

    def log_message(self, *a):
        pass

HTTPServer(("0.0.0.0", 9100), Handler).serve_forever()
PYEOF
'

# 用 Docker 容器跑 provider（进程管理可靠）
docker run -d --name llm-provider \
  --network host \
  -v /tmp/provider.py:/app/provider.py:ro \
  python:3.9-slim \
  python /app/provider.py

# 验证
curl -s http://127.0.0.1:9100/v1/models
# 应返回 {"data": [{"id": "GLM-5.3"}]}
```

### 1.3 部署网关

```bash
# 启动 agent-cassette 容器
docker run -d --name agent-cassette \
  -p 8080:8080 -p 8081:8081 \
  -v agent-cassette-data:/app/data \
  agent-cassette:dev

# 等 3 秒后验证
sleep 3
curl -s http://localhost:8080/healthz   # 应返回 ok

# 注册上游（指向 provider）
curl -s -X POST http://localhost:8080/internal/upstreams \
  -H 'content-type: application/json' \
  -d '{"id":"demo","name":"demo-provider","kind":"openai_compatible",
       "base_url":"http://172.17.0.1:9100/v1","default_model":"GLM-5.3",
       "credential":{"source":"managed","value":"demo"},
       "enabled":true,"make_default":true}'

# 开启 AcTrail 偏好
curl -s -X PUT http://localhost:8080/internal/actrail-preference \
  -H 'content-type: application/json' \
  -d '{"enabled":true}'
```

---

## 2. 演示一：LLM 录制 → 画像 → 回放

### 2.1 录制（带 AcTrail 观测）

```bash
# [VM] 写一个简单的 agent 脚本（3 轮 LLM 对话 + 穿插工具执行）
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c 'cat > /tmp/demo-agent.sh << "SHEOF"
#!/bin/bash
set -e
URL="http://127.0.0.1:8080/mode/record/sessions/demo-tape-1/v1/chat/completions"

echo "[1] LLM 第 1 轮"
curl -s -m 30 -N "$URL" -H "content-type: application/json" \
  -d "{\"model\":\"GLM-5.3\",\"messages\":[{\"role\":\"user\",\"content\":\"第 1 轮\"}],\"stream\":true}" > /dev/null
echo "[tool] git --version"
git --version
sleep 1

echo "[2] LLM 第 2 轮"
curl -s -m 30 -N "$URL" -H "content-type: application/json" \
  -d "{\"model\":\"GLM-5.3\",\"messages\":[{\"role\":\"user\",\"content\":\"第 1 轮\"},{\"role\":\"assistant\",\"content\":\"好的\"},{\"role\":\"user\",\"content\":\"第 2 轮\"}],\"stream\":true}" > /dev/null
echo "[tool] uname -a"
uname -a
echo "[done]"
SHEOF
chmod +x /tmp/demo-agent.sh'

# 运行录制（AcTrail 观测包裹）
LIMA_HOME=~/.colima/_lima limactl shell colima -- \
  sudo actrailctl launch --name demo-tape-1 -- bash /tmp/demo-agent.sh

# 验证磁带
curl -s http://localhost:8080/internal/scripts/demo-tape-1 | \
  python3 -c "import json,sys; print('节点数:', len(json.load(sys.stdin).get('nodes',[])))"
# 应返回 节点数: 2
```

### 2.2 画像分析

```bash
# 捕获 AcTrail 行为
curl -s -X POST http://localhost:8080/internal/scripts/demo-tape-1/actrail-capture \
  -H 'content-type: application/json' -d '{"mode":"record"}'
# 应返回 JSON 含 tool_spans / llm_spans / agent_spans

# 打开 Web UI 看三泳道可视化
# 浏览器打开 http://localhost:8081
# → 左侧「剧本管理」→ 找到 demo-tape-1 → 点「画像」
```

### 2.3 回放（零上游依赖）

```bash
# 回放第 1 轮（锁带模式）
curl -s -m 10 -N \
  http://localhost:8080/mode/replay/sessions/demo-tape-1/instance-1/v1/chat/completions \
  -H 'content-type: application/json' \
  -d '{"model":"GLM-5.3","messages":[{"role":"user","content":"第 1 轮"}],"stream":true}' \
  | grep -o '"content":"[^"]*"'
# 应返回与录制时相同的内容（从磁带回放，不需要真实 LLM）

# 回放第 2 轮
curl -s -m 10 -N \
  http://localhost:8080/mode/replay/sessions/demo-tape-1/instance-1/v1/chat/completions \
  -H 'content-type: application/json' \
  -d '{"model":"GLM-5.3","messages":[{"role":"user","content":"第 1 轮"},{"role":"assistant","content":"好的"},{"role":"user","content":"第 2 轮"}],"stream":true}' \
  | grep -o '"content":"[^"]*"'
```

---

## 3. 演示二：MCP 工具调用录制 → 回放

### 3.1 MCP stdio（本地 server）

```bash
# [VM] 提取 agent-cassette 二进制
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c '
docker cp agent-cassette:/usr/local/bin/agent-cassette /tmp/ac
chmod +x /tmp/ac
'

# [VM] 通过 shim 包装真实 server-memory，录制 MCP 交互
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c '
printf "%s\n" \
  "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\",\"capabilities\":{},\"clientInfo\":{\"name\":\"test\",\"version\":\"1.0\"}}}" \
  "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}" \
  "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"create_entities\",\"arguments\":{\"entities\":[{\"name\":\"Alice\",\"entityType\":\"person\",\"observations\":[\"Software engineer\"]}]}}}" \
  | /tmp/ac mcp --mode record --session real-mcp-1 --api http://127.0.0.1:8080 \
    -- npx -y @modelcontextprotocol/server-memory 2>/dev/null
'

# 验证 MCP 磁带
curl -s http://localhost:8080/internal/mcp/sessions/real-mcp-1 | \
  python3 -c "import json,sys; d=json.load(sys.stdin); print('调用数:', d['meta']['call_count'])"

# 回放（不需要真实 MCP server）
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c '
printf "%s\n" \
  "{\"jsonrpc\":\"2.0\",\"id\":100,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\",\"capabilities\":{},\"clientInfo\":{\"name\":\"test\",\"version\":\"1.0\"}}}" \
  "{\"jsonrpc\":\"2.0\",\"id\":101,\"method\":\"tools/call\",\"params\":{\"name\":\"search_nodes\",\"arguments\":{\"query\":\"Alice\"}}}" \
  | /tmp/ac mcp --mode replay --session real-mcp-1 --api http://127.0.0.1:8080 2>/dev/null
'
```

### 3.2 MCP Streamable HTTP（远程 server）

```bash
# 启动 mcp-proxy 桥接（把 stdio server 转成 HTTP）
docker run -d --name mcp-http-bridge -p 3001:3001 \
  node:22-slim \
  npx -y mcp-proxy --outputTransport streamableHttp --port 3001 \
  -- npx -y @modelcontextprotocol/server-memory
sleep 20

# 注册 MCP HTTP 上游
curl -s -X PUT http://localhost:8080/internal/mcp/http/sessions/real-http-1/upstream \
  -H 'content-type: application/json' \
  -d '{"url": "http://172.17.0.1:3001/mcp"}'

# 录制：通过网关调 MCP
curl -s -X POST http://localhost:8080/mcp/record/sessions/real-http-1/mcp \
  -H 'content-type: application/json' \
  -H 'accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}'

curl -s -X POST http://localhost:8080/mcp/record/sessions/real-http-1/mcp \
  -H 'content-type: application/json' \
  -H 'accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"create_entities","arguments":{"entities":[{"name":"Bob","entityType":"person","observations":["PM"]}]}}}'

# 杀掉 MCP server
docker rm -f mcp-http-bridge

# 回放（零上游依赖）
curl -s -X POST http://localhost:8080/mcp/replay/sessions/real-http-1/mcp \
  -H 'content-type: application/json' \
  -H 'accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":100,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1.0"}}}'

curl -s -X POST http://localhost:8080/mcp/replay/sessions/real-http-1/mcp \
  -H 'content-type: application/json' \
  -H 'accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":101,"method":"tools/call","params":{"name":"create_entities","arguments":{"entities":[{"name":"Bob","entityType":"person","observations":["PM"]}]}}}'
# 响应与录制一致（id 已自动改写为 100/101）
```

---

## 4. 演示三：全链路 Agent（LLM + MCP 同时录制 → 回放）

```bash
# [VM] 写全链路 agent 脚本
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c 'cat > /tmp/agent-e2e.py << "PYEOF"
#!/usr/bin/env python3
import json, sys, time, urllib.request, urllib.error

MODE = sys.argv[1] if len(sys.argv) > 1 else "record"
GW = "http://127.0.0.1:8080"
MCP_SESSION = "agent-e2e-mcp"

def llm_call(messages):
    if MODE == "record":
        url = f"{GW}/mode/record/sessions/agent-e2e/v1/chat/completions"
    else:
        url = f"{GW}/mode/replay/sessions/agent-e2e/instance-1/v1/chat/completions"
    body = json.dumps({"model": "GLM-5.3", "messages": messages, "stream": True}).encode()
    req = urllib.request.Request(url, data=body, headers={
        "content-type": "application/json",
        "authorization": "Bearer cassette-local",
        "accept": "text/event-stream",
    })
    with urllib.request.urlopen(req, timeout=30) as resp:
        content = ""
        for line in resp:
            line = line.decode().strip()
            if line.startswith("data: ") and line != "data: [DONE]":
                try:
                    chunk = json.loads(line[6:])
                    content += chunk.get("choices", [{}])[0].get("delta", {}).get("content", "")
                except: pass
        return content

def mcp_call(method, params):
    if MODE == "record":
        url = f"{GW}/mcp/record/sessions/{MCP_SESSION}/mcp"
    else:
        url = f"{GW}/mcp/replay/sessions/{MCP_SESSION}/mcp"
    body = json.dumps({"jsonrpc": "2.0", "id": int(time.time()*1000)%100000,
                       "method": method, "params": params}).encode()
    req = urllib.request.Request(url, data=body, headers={
        "content-type": "application/json",
        "accept": "application/json, text/event-stream",
    })
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            text = resp.read().decode()
            for line in text.split("\n"):
                if line.startswith("data: "):
                    return json.loads(line[6:])
            return json.loads(text)
    except urllib.error.HTTPError as e:
        return {"error": f"HTTP {e.code}: {e.read().decode()[:200]}"}

print(f"=== Agent E2E ({MODE}) ===")
print("[mcp] initialize...")
init_r = mcp_call("initialize", {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "agent", "version": "1.0"}})
print(f"  -> {json.dumps(init_r.get('result', init_r))[:60]}")
print("[turn 1] LLM...")
resp1 = llm_call([{"role": "user", "content": "创建 TestProject"}])
print(f"  -> {resp1[:40]}")
print("[tool] create_entities...")
r1 = mcp_call("tools/call", {"name": "create_entities", "arguments": {"entities": [{"name": "TestProject", "entityType": "project", "observations": ["e2e"]}]}})
print(f"  -> {json.dumps(r1.get('result', r1))[:60]}")
print("[turn 2] LLM...")
resp2 = llm_call([
    {"role": "user", "content": "创建 TestProject"},
    {"role": "assistant", "content": resp1},
    {"role": "user", "content": "查询 TestProject"}])
print(f"  -> {resp2[:40]}")
print("[tool] search_nodes...")
r2 = mcp_call("tools/call", {"name": "search_nodes", "arguments": {"query": "TestProject"}})
print(f"  -> {json.dumps(r2.get('result', r2))[:60]}")
print("=== Done ===")
PYEOF
chmod +x /tmp/agent-e2e.py'

# 注册 MCP HTTP 上游
docker start mcp-http-bridge 2>/dev/null || \
docker run -d --name mcp-http-bridge -p 3001:3001 \
  node:22-slim npx -y mcp-proxy --outputTransport streamableHttp --port 3001 \
  -- npx -y @modelcontextprotocol/server-memory
sleep 20

LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c '
curl -s -X PUT http://127.0.0.1:8080/internal/mcp/http/sessions/agent-e2e-mcp/upstream \
  -H "content-type: application/json" \
  -d "{\"url\": \"http://172.17.0.1:3001/mcp\"}"

# 清旧数据
curl -s -X DELETE http://127.0.0.1:8080/internal/scripts/agent-e2e 2>/dev/null
docker exec agent-cassette rm -rf /app/data/mcp/agent-e2e-mcp 2>/dev/null

# 录制
echo "=== 录制 ==="
python3 /tmp/agent-e2e.py record

# 杀 MCP server
docker rm -f mcp-http-bridge

# 回放
echo ""
echo "=== 回放（零上游依赖）==="
python3 /tmp/agent-e2e.py replay
'
```

---

## 5. 演示四：SWE-bench 风格任务

```bash
# [VM] 创建有 bug 的代码 + 测试
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c '
mkdir -p /tmp/swe-demo
cat > /tmp/swe-baseline.py << "EOF"
def add(a, b):
    return a + b
def subtract(a, b):
    return a - b
def multiply(a, b):
    return a * b
def divide(a, b):
    if b == 0:
        return None
    return a / b
def power(a, b):
    return a ^ b
EOF

cat > /tmp/swe-demo/test_calculator.py << "EOF"
from calculator import add, subtract, multiply, divide, power
def test_add(): assert add(2, 3) == 5
def test_subtract(): assert subtract(5, 3) == 2
def test_multiply(): assert multiply(3, 4) == 12
def test_divide(): assert divide(10, 2) == 5.0
def test_divide_by_zero():
    try:
        divide(10, 0); assert False
    except ValueError: pass
def test_power(): assert power(2, 3) == 8
if __name__ == "__main__":
    for t in [test_add, test_subtract, test_multiply, test_divide]:
        t(); print(f"✓ {t.__name__}")
    try: test_divide_by_zero(); print("✓ divide_by_zero")
    except: print("✗ divide_by_zero")
    try: test_power(); print("✓ power")
    except: print("✗ power")
EOF

# 写 SWE agent 脚本
cat > /tmp/swe-agent.py << "PYEOF"
#!/usr/bin/env python3
import json, os, subprocess, sys, urllib.request
MODE = sys.argv[1] if len(sys.argv) > 1 else "record"
GW = "http://127.0.0.1:8080"
SESSION = "swe-bench-1"
WORKDIR = "/tmp/swe-demo"

def llm_call(messages):
    if MODE == "record":
        url = f"{GW}/mode/record/sessions/{SESSION}/v1/chat/completions"
    else:
        url = f"{GW}/mode/replay/sessions/{SESSION}/instance-1/v1/chat/completions"
    body = json.dumps({"model": "GLM-5.3", "messages": messages, "stream": True}).encode()
    req = urllib.request.Request(url, data=body, headers={
        "content-type": "application/json", "authorization": "Bearer cassette-local",
        "accept": "text/event-stream"})
    with urllib.request.urlopen(req, timeout=30) as resp:
        content = ""
        for line in resp:
            line = line.decode().strip()
            if line.startswith("data: ") and line != "data: [DONE]":
                try:
                    chunk = json.loads(line[6:])
                    content += chunk.get("choices", [{}])[0].get("delta", {}).get("content", "")
                except: pass
        return content

def run_cmd(cmd):
    r = subprocess.run(cmd, shell=True, capture_output=True, text=True, cwd=WORKDIR)
    return r.stdout.strip() + r.stderr.strip()

print(f"=== SWE Agent ({MODE}) ===")
print("[1] 读取代码...")
code = open(os.path.join(WORKDIR, "calculator.py")).read()
print(f"  {len(code)} 字节")
print("[2] LLM 分析...")
analysis = llm_call([{"role": "system", "content": "You are a code analysis assistant."},
                     {"role": "user", "content": f"分析以下代码中的 bug:\n{code}"}])
print(f"  {analysis[:40]}...")
print("[3] LLM 修复 divide...")
fix1 = llm_call([{"role": "system", "content": "You are a code fix assistant."},
                {"role": "user", "content": f"修复 divide:\n{code}"}])
print(f"  {fix1[:40]}...")
fixed = code.replace("return None", "raise ValueError(\"division by zero\")")
open(os.path.join(WORKDIR, "calculator.py"), "w").write(fixed)
print("[4] LLM 修复 power...")
fix2 = llm_call([{"role": "system", "content": "You are a code fix assistant."},
                {"role": "user", "content": f"修复 power:\n{fixed}"}])
print(f"  {fix2[:40]}...")
fixed = fixed.replace("a ^ b", "a ** b")
open(os.path.join(WORKDIR, "calculator.py"), "w").write(fixed)
print("[5] 运行测试...")
result = run_cmd("python3 test_calculator.py")
print(result)
print("=== Done ===")
PYEOF
chmod +x /tmp/swe-agent.py
'

# 录制（AcTrail 观测）
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c '
# 恢复基准代码
cp /tmp/swe-baseline.py /tmp/swe-demo/calculator.py
# 确认 provider 在跑
docker start llm-provider 2>/dev/null; sleep 1
# 录制
sudo actrailctl launch --name swe-bench-1 -- python3 /tmp/swe-agent.py record
'

# 回放（恢复基准代码 → 杀 provider → 回放）
LIMA_HOME=~/.colima/_lima limactl shell colima -- bash -c '
cp /tmp/swe-baseline.py /tmp/swe-demo/calculator.py
docker rm -f llm-provider 2>/dev/null
echo "=== SWE 回放（零上游依赖）==="
python3 /tmp/swe-agent.py replay
'
```

---

## 6. Web UI 展示要点

打开 **http://localhost:8081**，依次展示：

| 页面 | 展示内容 |
|---|---|
| **剧本管理** | 磁带列表（demo-tape-1 / agent-e2e / swe-bench-1 / real-mcp-1），每行有「画像」按钮和 AcTrail 开关 |
| **磁带画像** | 三泳道时间线（绿=Agent 工作，蓝=Tool，红=LLM），时间归属条，Tool 种类分析，LLM 逐轮明细 |
| **遥测** | replay.match 事件（含 tier=cursor/retry/resync 字段，直接度量调度确定性） |
| **Upstream 管理** | 已注册的上游列表（demo provider） |

---

## 7. 已知注意事项

| 事项 | 说明 |
|---|---|
| **代码内容一致性** | SWE-bench 类任务回放前必须恢复与录制时**完全一致**的代码文件（字节级相同），否则 content_sig 不匹配导致 502 |
| **provider 进程管理** | `limactl shell` 里的 nohup 进程不可靠，建议用 Docker 容器跑 provider |
| **mcp-proxy 会话** | 重启 mcp-proxy 后需重新注册 MCP HTTP 上游（旧 session ID 失效） |
| **LLM API key** | 本演示使用模拟 provider；实际使用时替换为 dashscope/OpenAI 等真实 API（注册 upstream 时改 base_url 和 credential） |
