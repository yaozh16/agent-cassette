#!/usr/bin/env python3
"""Agent Cassette —— 框架开销指标基准脚本。

测量维度（对照 docs/architecture/01-project_target.zh.md 性能需求）：
  1. 回放档端到端开销（0 整形）：首 chunk 延迟 / 全响应延迟 p50/p99
  2. 定时精度：逐 chunk 到达与目标间隔的误差 mean/p99（目标 p99 <= 1ms 量级）
  3. 匹配开销：telemetry 中 edge.request -> replay.match 时间差（含 100K 前缀）
  4. 并发吞吐：50 并发稳态请求 req/s 与 p99
  5. 多剧本并发：1000 个异构剧本加载 + 匹配下的吞吐

用法：python3 scripts/overhead_bench.py
前置：已执行 cargo build --release
"""

import http.client
import json
import os
import socket
import statistics
import subprocess
import sys
import tempfile
import threading
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BIN = os.path.join(ROOT, "target", "release", "agent-cassette")


def free_port():
    s = socket.socket()
    s.bind(("127.0.0.1", 0))
    port = s.getsockname()[1]
    s.close()
    return port


def percentile(vals, p):
    if not vals:
        return 0.0
    s = sorted(vals)
    return s[min(int(len(s) * p), len(s) - 1)]


def write_script(root, script_id, prefix, chunks, ttft_ms=0, tpot_ms=5):
    d = os.path.join(root, script_id)
    os.makedirs(d, exist_ok=True)
    script = {
        "meta": {
            "id": script_id,
            "name": script_id,
            "version": 1,
            "created_at_us": 0,
            "source_session": None,
            "provider": "dashscope",
            "model": "GLM-5.2",
            "tags": [],
        },
        "nodes": [
            {
                "match_key": {"type": "prefix", "value": prefix},
                "response": {
                    "chunks": [
                        {"delta": f"c{i}", "ts_ms": i * tpot_ms, "tool_calls": []}
                        for i in range(chunks)
                    ],
                    "ttft_ms": ttft_ms,
                    "tpot_ms": tpot_ms,
                    "finish_reason": "stop",
                },
                "weight": 1.0,
            }
        ],
        "request_raw": None,
    }
    nodes = script.pop("nodes")
    script["meta"]["node_count"] = len(nodes)
    with open(os.path.join(d, "v1.meta.json"), "w") as f:
        json.dump(script, f)
    with open(os.path.join(d, "v1.nodes.jsonl"), "w") as f:
        for node in nodes:
            f.write(json.dumps(node) + "\n")


def make_config(port, script_root, telemetry_path, ttft, tpot, mode="direct"):
    return f"""
[gateway.transport]
listen_addr = "127.0.0.1:{port}"
[gateway.protocol]
[gateway.router]
default_mode = "replay"
[gateway.auth]
enabled = false
[gateway.control]
[gateway.telemetry]

[proxy.forward]
recording = false
[proxy.governance]
enabled = false
[proxy.account]
[proxy.provider]
provider = "dashscope"
model = "GLM-5.2"
api_base = "http://127.0.0.1:9/v1"
api_key_env = "UNUSED"
[proxy.trajectory]
[proxy.telemetry]

[recorder.session]
[recorder.builder]
[recorder.trim]
[recorder.format]
provider = "openai"
[recorder.version]
[recorder.telemetry]

[replay]
seed = 42
[replay.matcher]
select = "latest"
[replay.shaping]
mode = "{mode}"
[replay.shaping.direct]
ttft_ms = {ttft}
tpot_ms = {tpot}
[replay.shaping.model.base]
ttft_ms = {ttft}
tpot_ms = {tpot}
[replay.shaping.model.queue]
limit = 100
[replay.shaping.model.kv]
cache_hit_rate = 0.5
[replay.shaping.model.prefix]
tokens_per_ms = 100.0
[replay.shaping.model.pd]
separated = false
[replay.fault]
enabled = false

[script_store]
root = "{script_root}"
[control.runtime]
[control.script]
[control.account]
[telemetry]
export_path = "{telemetry_path}"
buffer_capacity = 1024
"""


def http_request(port, method, path, body=None, headers=None, timeout=120):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)
    payload = json.dumps(body) if body is not None else None
    h = {"Content-Type": "application/json"}
    if headers:
        h.update(headers)
    conn.request(method, path, body=payload, headers=h)
    resp = conn.getresponse()
    data = resp.read()
    conn.close()
    return resp.status, data


def sse_request(port, content="bench", headers=None):
    """流式请求，返回 (first_chunk_ms, full_ms, offsets, ok)。"""
    body = {
        "model": "GLM-5.2",
        "messages": [{"role": "user", "content": content}],
        "stream": True,
    }
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=120)
    h = {"Content-Type": "application/json"}
    if headers:
        h.update(headers)
    start = time.perf_counter()
    conn.request("POST", "/v1/chat/completions", body=json.dumps(body), headers=h)
    resp = conn.getresponse()
    first = None
    offsets = []
    done = False
    buf = b""
    while True:
        chunk = resp.read1(4096)
        if not chunk:
            break
        buf += chunk
        while b"\n" in buf:
            line, buf = buf.split(b"\n", 1)
            if line.startswith(b"data: "):
                data = line[6:].strip()
                if data == b"[DONE]":
                    done = True
                else:
                    try:
                        v = json.loads(data)
                        delta = v.get("choices", [{}])[0].get("delta", {})
                        if "content" in delta:
                            now = (time.perf_counter() - start) * 1000.0
                            if first is None:
                                first = now
                            offsets.append(now - first)
                    except Exception:
                        pass
    full = (time.perf_counter() - start) * 1000.0
    conn.close()
    return first, full, offsets, done


def start_server(config_text, workdir):
    cfg_path = os.path.join(workdir, "config.toml")
    with open(cfg_path, "w") as f:
        f.write(config_text)
    proc = subprocess.Popen(
        [BIN, "--config", cfg_path],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        cwd=workdir,
    )
    addr_line = [l for l in config_text.splitlines() if "listen_addr" in l][0]
    port = int(addr_line.split('"')[1].split(":")[-1])
    for _ in range(100):
        try:
            status, _ = http_request(port, "GET", "/healthz", timeout=1)
            if status == 200:
                return proc, port
        except Exception:
            time.sleep(0.05)
    proc.terminate()
    raise RuntimeError("server failed to start")


def stop_server(proc):
    proc.terminate()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()


def telemetry_match_deltas(telemetry_path):
    """从打点文件中提取 edge.request -> replay.match 的时间差（us）。"""
    events = []
    with open(telemetry_path) as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            try:
                events.append(json.loads(line))
            except Exception:
                pass
    by_req = {}
    for ev in events:
        by_req.setdefault(ev.get("request_id"), {})[ev.get("kind")] = ev.get("ts_us")
    deltas = []
    for req, kinds in by_req.items():
        if "edge.request" in kinds and "replay.match" in kinds:
            deltas.append(kinds["replay.match"] - kinds["edge.request"])
    return deltas


def report_row(name, values, unit="ms"):
    if not values:
        print(f"{name:<38} n/a")
        return
    print(
        f"{name:<38} p50={percentile(values, 0.5):9.2f} p99={percentile(values, 0.99):9.2f} "
        f"avg={statistics.mean(values):9.2f} max={max(values):9.2f} {unit} (n={len(values)})"
    )


def main():
    if not os.path.exists(BIN):
        print(f"binary not found: {BIN}\nrun: cargo build --release")
        return 1
    workdir = tempfile.mkdtemp(prefix="agent-cassette-bench-")
    # Replay uses the local script store and an empty upstream catalog.
    os.makedirs(os.path.join(workdir, "data"))
    with open(os.path.join(workdir, "data", "upstreams.json"), "w") as catalog:
        json.dump({"entries": []}, catalog)
    print("=" * 78)
    print("Agent Cassette 框架开销指标（replay 档，release 构建）")
    print("=" * 78)

    results = {}

    # Phase A: 端到端开销（0 整形）
    scripts_a = os.path.join(workdir, "scripts-a")
    os.makedirs(scripts_a)
    write_script(scripts_a, "s1", "bench", chunks=5, ttft_ms=0, tpot_ms=0)
    telemetry_a = os.path.join(workdir, "a.ndjson")
    port_a = free_port()
    proc, port = start_server(make_config(port_a, scripts_a, telemetry_a, 0, 0), workdir)
    print("\n[1] 端到端开销（ttft=0, tpot=0，框架自身处理开销）")
    for _ in range(20):
        sse_request(port, "bench")
    firsts, fulls = [], []
    for _ in range(300):
        first, full, _, ok = sse_request(port, "bench")
        if ok and first is not None:
            firsts.append(first)
            fulls.append(full)
    report_row("首 chunk 延迟（框架开销）", firsts)
    report_row("全响应延迟", fulls)
    deltas = telemetry_match_deltas(telemetry_a)
    report_row("匹配+路由开销（telemetry 推断）", [d / 1000.0 for d in deltas])
    results["overhead_first_p99"] = percentile(firsts, 0.99)
    stop_server(proc)

    # Phase B: 定时精度（ttft=10, tpot=5，30 chunks）
    scripts_b = os.path.join(workdir, "scripts-b")
    os.makedirs(scripts_b)
    write_script(scripts_b, "s1", "bench", chunks=30, ttft_ms=10, tpot_ms=5)
    telemetry_b = os.path.join(workdir, "b.ndjson")
    port_b = free_port()
    proc, port = start_server(make_config(port_b, scripts_b, telemetry_b, 10, 5), workdir)
    print("\n[2] 定时精度（目标 ttft=10ms, tpot=5ms，30 chunks）")
    gap_errors = []
    first_errors = []
    for _ in range(5):
        first, _, offsets, ok = sse_request(port, "bench")
        if not ok or first is None:
            continue
        first_errors.append(abs(first - 10.0))
        for i in range(len(offsets) - 1):
            gap_errors.append(abs((offsets[i + 1] - offsets[i]) - 5.0))
    report_row("首 chunk 误差（目标 10ms）", first_errors)
    report_row("逐 chunk 间隔误差（目标 5ms）", gap_errors)
    results["timing_error_p99"] = percentile(gap_errors, 0.99)
    stop_server(proc)

    # Phase C: 100K 前缀匹配
    scripts_c = os.path.join(workdir, "scripts-c")
    os.makedirs(scripts_c)
    big = "A" * 100_000
    write_script(scripts_c, "big", big, chunks=1, ttft_ms=0, tpot_ms=0)
    telemetry_c = os.path.join(workdir, "c.ndjson")
    port_c = free_port()
    proc, port = start_server(make_config(port_c, scripts_c, telemetry_c, 0, 0), workdir)
    print("\n[3] 100K token 前缀匹配")
    firsts = []
    for _ in range(50):
        first, _, _, ok = sse_request(port, big + "x")
        if ok and first is not None:
            firsts.append(first)
    report_row("首 chunk 延迟（含 100K 前缀匹配）", firsts)
    deltas = telemetry_match_deltas(telemetry_c)
    report_row("匹配+路由开销（telemetry 推断）", [d / 1000.0 for d in deltas])
    results["match_100k_p99"] = percentile(firsts, 0.99)
    stop_server(proc)

    # Phase D: 并发吞吐（50 并发 × 500 请求，0 整形）
    scripts_d = os.path.join(workdir, "scripts-d")
    os.makedirs(scripts_d)
    write_script(scripts_d, "s1", "bench", chunks=2, ttft_ms=0, tpot_ms=0)
    telemetry_d = os.path.join(workdir, "d.ndjson")
    port_d = free_port()
    proc, port = start_server(make_config(port_d, scripts_d, telemetry_d, 0, 0), workdir)
    print("\n[4] 并发吞吐（50 并发 × 500 请求）")
    total = 500
    concurrency = 50
    lock = threading.Lock()
    latencies = []
    counter = {"n": 0, "ok": 0}

    def worker():
        while True:
            with lock:
                if counter["n"] >= total:
                    return
                counter["n"] += 1
            t0 = time.perf_counter()
            first, full, _, ok = sse_request(port, "bench")
            lat = (time.perf_counter() - t0) * 1000.0
            with lock:
                latencies.append(lat)
                if ok:
                    counter["ok"] += 1

    start = time.perf_counter()
    threads = [threading.Thread(target=worker) for _ in range(concurrency)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    elapsed = time.perf_counter() - start
    print(f"吞吐: {total / elapsed:9.1f} req/s（{total} 请求 / {elapsed:.2f}s，成功 {counter['ok']}）")
    report_row("请求级延迟（端到端）", latencies)
    results["throughput_reqs"] = total / elapsed
    stop_server(proc)

    # Phase E: 1000 个异构剧本并发
    scripts_e = os.path.join(workdir, "scripts-e")
    os.makedirs(scripts_e)
    for i in range(1000):
        write_script(scripts_e, f"bench{i:04d}", f"bench{i:04d}", chunks=2, ttft_ms=0, tpot_ms=0)
    telemetry_e = os.path.join(workdir, "e.ndjson")
    port_e = free_port()
    proc, port = start_server(make_config(port_e, scripts_e, telemetry_e, 0, 0), workdir)
    print("\n[5] 1000 个异构剧本并发回放")
    total = 400
    concurrency = 50
    lock = threading.Lock()
    latencies = []
    counter = {"n": 0, "ok": 0}

    def worker_e():
        while True:
            with lock:
                if counter["n"] >= total:
                    return
                i = counter["n"]
                counter["n"] += 1
            t0 = time.perf_counter()
            first, full, _, ok = sse_request(port, f"bench{i:04d}")
            lat = (time.perf_counter() - t0) * 1000.0
            with lock:
                latencies.append(lat)
                if ok:
                    counter["ok"] += 1

    start = time.perf_counter()
    threads = [threading.Thread(target=worker_e) for _ in range(concurrency)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    elapsed = time.perf_counter() - start
    print(f"吞吐: {total / elapsed:9.1f} req/s（1000 剧本 / 400 请求，成功 {counter['ok']}）")
    report_row("请求级延迟（端到端）", latencies)
    results["throughput_1000_scripts"] = total / elapsed
    stop_server(proc)

    # Phase F: 并发定时精度（100 并发流式回放，10 chunk，ttft=10ms / tpot=5ms）
    scripts_f = os.path.join(workdir, "scripts-f")
    os.makedirs(scripts_f)
    write_script(scripts_f, "s1", "bench", chunks=10, ttft_ms=10, tpot_ms=5)
    telemetry_f = os.path.join(workdir, "f.ndjson")
    port_f = free_port()
    proc, port = start_server(make_config(port_f, scripts_f, telemetry_f, 10, 5), workdir)
    print("\n[6] 并发定时精度（100 并发 × 20 请求，目标间隔 5ms）")
    gap_errors = []
    lock = threading.Lock()
    counter = {"n": 0}

    def worker_f():
        while True:
            with lock:
                if counter["n"] >= 20:
                    return
                counter["n"] += 1
            first, _, offsets, ok = sse_request(port, "bench")
            if not ok or first is None:
                continue
            with lock:
                for i in range(len(offsets) - 1):
                    gap_errors.append(abs((offsets[i + 1] - offsets[i]) - 5.0))

    threads = [threading.Thread(target=worker_f) for _ in range(100)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    report_row("并发下逐 chunk 间隔误差", gap_errors)
    results["concurrent_timing_p99"] = percentile(gap_errors, 0.99)
    stop_server(proc)

    print("\n" + "=" * 78)
    print("汇总（框架自身开销，replay 档）")
    print(f"  首 chunk 框架开销 p99      : {results['overhead_first_p99']:.2f} ms")
    print(f"  定时误差 p99               : {results['timing_error_p99']:.2f} ms（目标 ≤ 1ms 量级）")
    print(f"  100K 前缀匹配首 chunk p99  : {results['match_100k_p99']:.2f} ms")
    print(f"  50 并发吞吐                : {results['throughput_reqs']:.0f} req/s")
    print(f"  1000 剧本并发吞吐          : {results['throughput_1000_scripts']:.0f} req/s")
    print(f"  100 并发定时误差 p99       : {results['concurrent_timing_p99']:.2f} ms（单流 p99={results['timing_error_p99']:.2f} ms）")
    print("=" * 78)
    return 0


if __name__ == "__main__":
    sys.exit(main())
