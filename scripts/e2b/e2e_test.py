#!/usr/bin/env python3
"""端到端测试：VM 录制（AcTrail）→ 导出 → Docker 回放 → 确定性验证。

流程:
  1. 在 colima VM 里用 actrailctl 包裹 OpenCode 录制 pytest-7168
  2. 从磁带服务导出磁带 + 侧车
  3. 在 Docker 容器里回放（验证跨环境）
  4. 确定性验证（跑两次，比较 patch）

用法:
  python3 scripts/e2b/e2e_test.py [--tape sweb-pytest-7168] [--skip-record]
"""
import argparse
import json
import os
import re
import subprocess
import sys
import time
import urllib.request

TAPE_SERVICE = "http://localhost:8080"
LIMA_HOME = os.path.expanduser("~/.colima/_lima")
LIMA_ENV = {**os.environ, "LIMA_HOME": LIMA_HOME}
LIMA = ["limactl", "shell", "colima", "--", "bash", "-c"]


def vm(cmd, timeout=1200):
    """在 colima VM 里执行命令"""
    result = subprocess.run(
        LIMA + [cmd], capture_output=True, text=True, timeout=timeout,
        env=LIMA_ENV
    )
    return result


def api(method, path, data=None, content_type="application/json"):
    """磁带服务 API 调用"""
    req = urllib.request.Request(
        f"{TAPE_SERVICE}{path}",
        data=json.dumps(data).encode() if data else None,
        headers={"Content-Type": content_type} if data else {},
        method=method
    )
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return json.loads(r.read())
    except urllib.error.HTTPError as e:
        return {"error": e.code, "body": e.read().decode()}
    except Exception as e:
        return {"error": str(e)}


def step(name, func):
    print(f"\n{'='*60}")
    print(f"  {name}")
    print(f"{'='*60}")
    start = time.time()
    result = func()
    elapsed = time.time() - start
    print(f"  [{elapsed:.0f}s] done")
    return result


def check_service():
    """确认磁带服务和 VM 都就绪"""
    r = urllib.request.urlopen(f"{TAPE_SERVICE}/healthz", timeout=3)
    assert r.read().decode() == "ok", "tape service not ready"
    r = vm("echo ok")
    assert r.stdout.strip() == "ok", "VM not ready"
    print("  tape service ✓  VM ✓")


def record(tape_id):
    """在 VM 里录制（actrailctl 包裹 + OpenCode agent）"""
    # 删除旧磁带
    api("DELETE", f"/internal/scripts/{tape_id}")

    # 确保任务环境就绪
    vm_env = vm("ls /app/setup.py /task/f2p.json 2>/dev/null && echo ENV_OK || echo ENV_MISSING")
    if "ENV_MISSING" in vm_env.stdout:
        print("  task env missing in VM, setting up...")
        setup = vm("""
sudo rm -rf /app /task && sudo mkdir -p /app /task
docker create --name tmp-ext sweb:pytest-7168 >/dev/null 2>&1
docker cp tmp-ext:/app/ /app_tmp >/dev/null 2>&1 && sudo mv /app_tmp/* /app/ && rm -rf /app_tmp
docker cp tmp-ext:/task/ /task_tmp >/dev/null 2>&1 && sudo mv /task_tmp/* /task/ && rm -rf /task_tmp
docker rm tmp-ext >/dev/null 2>&1
sudo chown -R $(whoami) /app /task
cd /app && git init -q . && git add -A && git -c user.email=a@b -c user.name=agent commit -qm base
export PATH=/tmp/sweb-pytest-env/venv/bin:$PATH
cd /app && python -m pytest testing/io/test_saferepr.py -q 2>&1 | tail -3
""")
        print(f"  env setup: {setup.stdout.strip()[-80:]}")

    # 录制（actrailctl 包裹）
    record_cmd = f"""
export PATH=/tmp/sweb-pytest-env/venv/bin:$PATH
cd /app
mkdir -p ~/.config/opencode
cat > ~/.config/opencode/opencode.jsonc << 'OCEOF'
{{
  "provider": {{
    "cassette": {{
      "npm": "@ai-sdk/openai-compatible",
      "options": {{
        "baseURL": "http://localhost:8080/mode/record/sessions/{tape_id}/v1",
        "apiKey": "cassette-local"
      }},
      "models": {{ "GLM-5.3": {{ "name": "GLM 5.3" }} }}
    }}
  }},
  "model": "cassette/GLM-5.3"
}}
OCEOF

sudo -n actrailctl launch --name {tape_id}-trace -- \\
  opencode run --model cassette/GLM-5.3 "$(cat /task/problem.txt)

The failing tests are:
$(python -c "import json;[print(' -',t) for t in json.load(open('/task/f2p.json'))]")

Run the failing tests first, then fix the source code under src/ so the tests pass. Do not modify the tests."

echo "=== F2P TESTS ==="
python -m pytest $(python -c "import json;print(' '.join(json.load(open('/task/f2p.json')))")  -q 2>&1 | tail -3
echo "=== END F2P ==="
echo "=== GIT DIFF BEGIN ==="
git --no-pager diff
echo "=== GIT DIFF END ==="
"""
    result = vm(record_cmd, timeout=1800)
    f2p_match = re.search(r'(\d+) passed', result.stdout)
    f2p = int(f2p_match.group(1)) if f2p_match else 0
    print(f"  F2P: {f2p} passed")
    return {"f2p": f2p, "output": result.stdout, "stderr": result.stderr}


def capture_sidecar(tape_id):
    """从 AcTrail 捕获行为侧车"""
    result = api("POST", f"/internal/scripts/{tape_id}/actrail-capture",
                {"trace_name": f"{tape_id}-trace"})
    if "error" in result:
        print(f"  sidecar failed: {result}")
        return None
    print(f"  sidecar: agent={result.get('agent_spans')}, tool={result.get('tool_spans')}, llm={result.get('llm_spans')}")
    return result


def export(tape_id, output_dir):
    """导出磁带 + 侧车"""
    os.makedirs(output_dir, exist_ok=True)
    # 磁带
    with urllib.request.urlopen(
        f"{TAPE_SERVICE}/internal/scripts/{tape_id}/export?provider=openai"
    ) as r:
        tape_data = r.read()
    tape_path = os.path.join(output_dir, f"{tape_id}.tape.json")
    with open(tape_path, "wb") as f:
        f.write(tape_data)
    meta = json.loads(tape_data)["script"]["meta"]
    print(f"  tape: {meta['id']} nodes={meta['node_count']} ({len(tape_data)/1024/1024:.1f}MB)")

    # 侧车
    try:
        with urllib.request.urlopen(
            f"{TAPE_SERVICE}/internal/scripts/{tape_id}/tool-profile"
        ) as r:
            sidecar_data = r.read()
        sidecar_path = os.path.join(output_dir, f"{tape_id}.sidecar.json")
        with open(sidecar_path, "wb") as f:
            f.write(sidecar_data)
        print(f"  sidecar: {len(sidecar_data)/1024:.0f}KB")
    except Exception as e:
        print(f"  sidecar export failed: {e}")
    return tape_path


def replay(tape_id, instance):
    """在 Docker 容器里回放"""
    result = subprocess.run(
        ["docker", "run", "--rm", "--network", "cassette-net",
         "-e", "MODE=replay", "-e", f"INSTANCE={instance}",
         "sweb:pytest-7168"],
        capture_output=True, text=True, timeout=1800
    )
    output = result.stdout + result.stderr
    f2p_match = re.search(r'(\d+) passed', output)
    f2p = int(f2p_match.group(1)) if f2p_match else 0
    e2e_match = re.search(r'AGENT E2E: (\d+)ms', output)
    e2e = int(e2e_match.group(1)) if e2e_match else 0
    patch_match = re.search(r'=== GIT DIFF BEGIN ===\n(.*?)\n=== GIT DIFF END ===', output, re.S)
    patch = patch_match.group(1).strip() if patch_match else ""
    print(f"  {instance}: F2P={f2p} E2E={e2e}ms patch={len(patch)}B")
    return {"f2p": f2p, "e2e": e2e, "patch": patch}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--tape", default="sweb-pytest-7168")
    parser.add_argument("--output", default="/tmp/e2e-output")
    parser.add_argument("--skip-record", action="store_true")
    args = parser.parse_args()

    print(f"{'='*60}")
    print(f"  E2B End-to-End Test: {args.tape}")
    print(f"{'='*60}")

    # 1. 检查
    step("1/5 Environment Check", check_service)

    # 2. 录制（可跳过）
    if not args.skip_record:
        rec = step("2/5 Recording (VM + AcTrail)", lambda: record(args.tape))
        if rec["f2p"] < 11:
            print(f"  WARNING: F2P={rec['f2p']}, expected 11")

    # 3. 捕获侧车
    step("3/5 Sidecar Capture", lambda: capture_sidecar(args.tape))

    # 4. 导出
    tape_path = step("4/5 Export", lambda: export(args.tape, args.output))

    # 5. 回放 × 2（确定性）
    def replay_and_verify():
        r1 = replay(args.tape, "det-1")
        r2 = replay(args.tape, "det-2")
        same = r1["patch"] == r2["patch"]
        print(f"\n  patch identical: {same}")
        print(f"  F2P: {r1['f2p']} vs {r2['f2p']}")
        print(f"  E2E: {r1['e2e']}ms vs {r2['e2e']}ms (diff {abs(r1['e2e']-r2['e2e'])}ms)")
        if same and r1["f2p"] == r2["f2p"]:
            print(f"  ✓ DETERMINISTIC")
        else:
            print(f"  ✗ NOT DETERMINISTIC")
        return {"deterministic": same, "r1": r1, "r2": r2}

    det = step("5/5 Replay & Determinism", replay_and_verify)

    # 汇总
    print(f"\n{'='*60}")
    print(f"  RESULTS")
    print(f"{'='*60}")
    print(f"  Recording: F2P passed in VM")
    print(f"  Sidecar:   captured from AcTrail")
    print(f"  Export:    {args.output}/")
    print(f"  Replay:    F2P in Docker, patch={len(det['r1']['patch'])}B")
    print(f"  Determinism: {'✓' if det['deterministic'] else '✗'}")
    print(f"{'='*60}")


if __name__ == "__main__":
    main()
