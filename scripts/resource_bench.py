#!/usr/bin/env python3
"""资源开销基准：RSS 内存 / CPU / 文件描述符 / 吞吐。

测量维度：
  1. RSS：基线 -> 加压峰值 -> 结束后（内存增长 / 泄漏检测）
  2. CPU：user+sys 时间、加压期 CPU 占用率、每请求 CPU 毫秒
  3. FD：进程文件描述符数量（泄漏检测）
  4. 吞吐：50 并发回放请求 req/s

用法：python3 scripts/resource_bench.py
前置：已执行 cargo build --release
"""

import http.client
import json
import os
import socket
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


def write_script(root, script_id, prefix, chunks=2):
    d = os.path.join(root, script_id)
    os.makedirs(d, exist_ok=True)
    script = {
        "meta": {
            "id": script_id,
            "name": script_id,
            "version": 1,
            "created_at_us": 0,
            "node_count": 1,
            "source_session": None,
            "provider": "dashscope",
            "model": "GLM-5.2",
            "tags": [],
        },
        "request_raw": None,
    }
    nodes = []
    for i in range(chunks):
        nodes.append(
            {
                "match_key": {"type": "prefix", "value": f"{prefix}{i}"},
                "response": {
                    "chunks": [
                        {"delta": f"C{i}", "ts_ms": 0},
                    ],
                    "ttft_ms": 0,
                    "tpot_ms": 0,
                    "finish_reason": "stop",
                },
                "weight": 1.0,
            }
        )
    with open(os.path.join(d, "v1.meta.json"), "w") as f:
        json.dump(script, f, ensure_ascii=False)
    with open(os.path.join(d, "v1.nodes.jsonl"), "w") as f:
        for node in nodes:
            f.write(json.dumps(node, ensure_ascii=False) + "\n")


def make_config(port, script_root, telemetry_path):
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
mode = "direct"
[replay.shaping.direct]
ttft_ms = 0
tpot_ms = 0
[replay.shaping.model.base]
ttft_ms = 0
tpot_ms = 0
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
flush_interval_ms = 50
"""


def read_rss(pid):
    with open(f"/proc/{pid}/status") as f:
        for line in f:
            if line.startswith("VmRSS:"):
                return int(line.split()[1])  # kB
    return 0


def read_cpu(pid):
    with open(f"/proc/{pid}/stat") as f:
        data = f.read()
    data = data[data.rfind(")") + 2 :].split()
    # 去掉 comm 后：state(3) ppid(4) ... utime(14) stime(15)
    utime = int(data[12])
    stime = int(data[13])
    return utime + stime


def read_fds(pid):
    try:
        return len(os.listdir(f"/proc/{pid}/fd"))
    except OSError:
        return 0


def tck():
    return os.sysconf(os.sysconf_names["SC_CLK_TCK"])


def main():
    if not os.path.exists(BIN):
        print(f"binary not found: {BIN}\nrun: cargo build --release")
        return 1
    workdir = tempfile.mkdtemp(prefix="agent-cassette-res-")
    # Replay uses the local script store and an empty upstream catalog.
    os.makedirs(os.path.join(workdir, "data"))
    with open(os.path.join(workdir, "data", "upstreams.json"), "w") as catalog:
        json.dump({"entries": []}, catalog)
    scripts = os.path.join(workdir, "scripts")
    os.makedirs(scripts)
    script_count = 100
    for i in range(script_count):
        write_script(scripts, f"bench{i:04d}", f"bench{i:04d}", chunks=1)
    telemetry_path = os.path.join(workdir, "telemetry.ndjson")
    port = free_port()
    cfg_path = os.path.join(workdir, "config.toml")
    with open(cfg_path, "w") as f:
        f.write(make_config(port, scripts, telemetry_path))

    proc = subprocess.Popen(
        [BIN, "--config", cfg_path],
        cwd=workdir,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    pid = proc.pid
    for _ in range(100):
        try:
            c = http.client.HTTPConnection("127.0.0.1", port, timeout=1)
            c.request("GET", "/healthz")
            if c.getresponse().status == 200:
                c.close()
                break
        except OSError:
            pass
        time.sleep(0.05)

    baseline_rss = read_rss(pid)
    baseline_cpu = read_cpu(pid)
    baseline_fds = read_fds(pid)

    samples = []
    stop = threading.Event()

    def sampler():
        while not stop.is_set():
            samples.append((time.time(), read_rss(pid), read_cpu(pid), read_fds(pid)))
            time.sleep(0.1)

    th = threading.Thread(target=sampler)
    th.start()

    total = 10000
    concurrency = 50
    lock = threading.Lock()
    counter = {"n": 0, "ok": 0}
    lat = []

    def worker():
        while True:
            with lock:
                if counter["n"] >= total:
                    break
                i = counter["n"]
                counter["n"] += 1
            body = json.dumps(
                {
                    "model": "GLM-5.2",
                    "messages": [
                        {
                            "role": "user",
                            "content": f"bench{i % script_count:04d}0x",
                        }
                    ],
                    "stream": True,
                }
            )
            t0 = time.perf_counter()
            try:
                conn = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
                conn.request(
                    "POST",
                    "/mode/replay/v1/chat/completions",
                    body=body,
                    headers={"content-type": "application/json"},
                )
                resp = conn.getresponse()
                resp.read()
                conn.close()
                with lock:
                    lat.append((time.perf_counter() - t0) * 1000.0)
                    if resp.status == 200:
                        counter["ok"] += 1
            except OSError:
                pass

    start = time.perf_counter()
    threads = [threading.Thread(target=worker) for _ in range(concurrency)]
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    elapsed = time.perf_counter() - start
    time.sleep(0.5)
    stop.set()
    th.join()

    end_rss = read_rss(pid)
    end_cpu = read_cpu(pid)
    end_fds = read_fds(pid)
    proc.terminate()
    proc.wait(timeout=5)

    ticks = tck()
    cpu_sec = (end_cpu - baseline_cpu) / ticks
    peak_rss = max(s[1] for s in samples) if samples else end_rss
    util = cpu_sec / elapsed * 100.0
    per_req_cpu = cpu_sec / total * 1000.0

    print("=" * 78)
    print("资源开销指标（replay 档，release 构建，10K 请求）")
    print("=" * 78)
    print(f"吞吐                  : {total / elapsed:9.1f} req/s（成功 {counter['ok']}/{total}）")
    print(f"RSS 基线               : {baseline_rss / 1024:9.2f} MiB")
    print(f"RSS 峰值               : {peak_rss / 1024:9.2f} MiB")
    print(f"RSS 结束               : {end_rss / 1024:9.2f} MiB（基线 +{(end_rss - baseline_rss) / 1024:.2f} MiB）")
    print(f"CPU user+sys           : {cpu_sec:9.3f} s（加压期占用 {util:.1f}%）")
    print(f"每请求 CPU             : {per_req_cpu:9.4f} ms")
    print(f"FD 基线 / 结束         : {baseline_fds} / {end_fds}")
    if lat:
        lat.sort()
        print(
            f"请求级延迟              : p50={lat[len(lat) // 2]:.2f} "
            f"p99={lat[int(len(lat) * 0.99)]:.2f} ms"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
