#!/usr/bin/env python3
"""E2B/VM 沙箱录制编排：spawn 沙箱 → AcTrail 追踪 → 导出磁带+侧车。

支持两种后端：
  - E2B 云（需 E2B_API_KEY）
  - 本地 QEMU/colima VM（默认，无需 key）

用法:
  python3 e2b_record.py --task pytest-7168 --tape sweb-pytest-7168
  python3 e2b_record.py --task pytest-7168 --backend local
"""
import argparse
import json
import os
import subprocess
import sys
import time
import urllib.request

TAPE_SERVICE = os.environ.get("TAPE_SERVICE", "http://localhost:28652")


def check_tape_service():
    """确认磁带服务可达"""
    try:
        with urllib.request.urlopen(f"{TAPE_SERVICE}/healthz", timeout=3) as r:
            if r.read().decode() != "ok":
                print("ERROR: tape service not healthy")
                sys.exit(1)
    except Exception as e:
        print(f"ERROR: cannot reach tape service at {TAPE_SERVICE}: {e}")
        sys.exit(1)


def delete_tape(tape_id):
    """删除旧磁带（如果存在）"""
    req = urllib.request.Request(
        f"{TAPE_SERVICE}/internal/scripts/{tape_id}", method="DELETE"
    )
    try:
        urllib.request.urlopen(req, timeout=5)
        print(f"  old tape deleted: {tape_id}")
    except Exception:
        pass  # 不存在就跳过


def run_local_sandbox(tape_id, trace_name):
    """本地 VM 后端：在 colima VM 里直接跑 agent + AcTrail"""
    # 在 VM 里创建工作目录
    vm_cmd = f"""
rm -rf /app /task
mkdir -p /app /task /output

# 准备任务环境（从 Docker 镜像提取或 git clone）
# 这里用 pytest-7168 作为示例
cd /app
git clone -q https://github.com/pytest-dev/pytest . 2>/dev/null || true
# 在实际使用中，任务源码应从配置或数据集加载

# 配置 OpenCode
mkdir -p ~/.config/opencode
cat > ~/.config/opencode/opencode.jsonc << 'OCEOF'
{{
  "$schema": "https://opencode.ai/config.json",
  "provider": {{
    "cassette": {{
      "npm": "@ai-sdk/openai-compatible",
      "name": "Cassette",
      "options": {{
        "baseURL": "{TAPE_SERVICE}/mode/record/sessions/{tape_id}/v1",
        "apiKey": "cassette-local"
      }},
      "models": {{ "GLM-5.3": {{ "name": "GLM 5.3" }} }}
    }}
  }},
  "model": "cassette/GLM-5.3"
}}
OCEOF

echo "=== recording started: {tape_id} ==="
AGENT_START=$(date +%s%N)

sudo -n actrailctl launch --name {trace_name} -- \\
  opencode run --model cassette/GLM-5.3 "Fix the bug in the test"

AGENT_END=$(date +%s%N)
echo "=== AGENT E2E: $(( (AGENT_END - AGENT_START) / 1000000 ))ms ==="
"""
    result = subprocess.run(
        ["bash", "-c", vm_cmd],
        capture_output=True, text=True, timeout=1800
    )
    return result


def run_e2b_sandbox(tape_id, trace_name):
    """E2B 云后端：spawn microVM + 运行 agent"""
    from e2b import Sandbox  # pip install e2b

    sb = Sandbox(timeout=1800)
    try:
        # 上传配置和任务文件
        sb.files.write("/root/.config/opencode/opencode.jsonc", json.dumps({
            "provider": {
                "cassette": {
                    "npm": "@ai-sdk/openai-compatible",
                    "options": {
                        "baseURL": f"{TAPE_SERVICE}/mode/record/sessions/{tape_id}/v1",
                        "apiKey": "cassette-local"
                    },
                    "models": {"GLM-5.3": {"name": "GLM 5.3"}}
                }
            },
            "model": "cassette/GLM-5.3"
        }))

        # 准备任务环境
        sb.commands.run("mkdir -p /app && cd /app")

        # 启动 AcTrail（eBPF 在 Firecracker microVM 内可用）
        sb.commands.run("actraild &")  # 后台启动 eBPF 守护进程
        time.sleep(2)  # 等 eBPF 程序加载

        # 运行 agent
        result = sb.commands.run(
            f'opencode run --model cassette/GLM-5.3 "Fix the bug"',
            timeout=1800
        )
        print(result.stdout)
        return result
    finally:
        sb.close()


def capture_sidecar(tape_id, trace_name):
    """从磁带服务调用 actrail-capture 生成侧车"""
    req = urllib.request.Request(
        f"{TAPE_SERVICE}/internal/scripts/{tape_id}/actrail-capture",
        data=json.dumps({"trace_name": trace_name}).encode(),
        headers={"Content-Type": "application/json"},
        method="POST"
    )
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            data = json.loads(r.read())
            print(f"  sidecar: agent={data.get('agent_spans')}, "
                  f"tool={data.get('tool_spans')}, llm={data.get('llm_spans')}")
            return data
    except Exception as e:
        print(f"  sidecar capture failed: {e}")
        return None


def export_tape(tape_id, output_dir):
    """导出磁带 JSON"""
    os.makedirs(output_dir, exist_ok=True)
    with urllib.request.urlopen(
        f"{TAPE_SERVICE}/internal/scripts/{tape_id}/export?provider=openai"
    ) as r:
        data = r.read()
    path = os.path.join(output_dir, f"{tape_id}.tape.json")
    with open(path, "wb") as f:
        f.write(data)
    print(f"  tape exported: {path} ({len(data)/1024/1024:.1f}MB)")


def export_sidecar(tape_id, output_dir):
    """导出侧车 JSON"""
    path = os.path.join(output_dir, f"{tape_id}.sidecar.json")
    try:
        with urllib.request.urlopen(
            f"{TAPE_SERVICE}/internal/scripts/{tape_id}/tool-profile"
        ) as r:
            data = r.read()
        with open(path, "wb") as f:
            f.write(data)
        print(f"  sidecar exported: {path}")
    except Exception as e:
        print(f"  sidecar export failed: {e}")


def main():
    parser = argparse.ArgumentParser(description="E2B/VM sandbox recording")
    parser.add_argument("--tape", required=True, help="tape ID (e.g. sweb-pytest-7168)")
    parser.add_argument("--trace", default=None, help="AcTrail trace name")
    parser.add_argument("--backend", choices=["e2b", "local"], default="local")
    parser.add_argument("--output", default=".", help="output directory for exports")
    args = parser.parse_args()

    trace_name = args.trace or f"{args.tape}-trace"
    print(f"=== Recording: tape={args.tape} backend={args.backend} trace={trace_name} ===")

    # 1. 检查磁带服务
    check_tape_service()

    # 2. 删除旧磁带
    delete_tape(args.tape)

    # 3. 运行 agent（录制）
    print("\n--- agent running ---")
    if args.backend == "e2b":
        result = run_e2b_sandbox(args.tape, trace_name)
    else:
        result = run_local_sandbox(args.tape, trace_name)

    if result.returncode != 0:
        print(f"ERROR: agent exited with code {result.returncode}")
        if hasattr(result, 'stderr'):
            print(result.stderr[-500:])

    # 4. 捕获侧车
    print("\n--- capturing sidecar ---")
    capture_sidecar(args.tape, trace_name)

    # 5. 导出
    print("\n--- exporting ---")
    export_tape(args.tape, args.output)
    export_sidecar(args.tape, args.output)

    print(f"\n=== Recording complete: {args.tape} ===")


if __name__ == "__main__":
    main()
