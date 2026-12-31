#!/usr/bin/env python3
"""E2B/VM 沙箱回放编排：spawn 沙箱 → 磁带回放 → 验证确定性。

用法:
  python3 e2b_replay.py --tape sweb-pytest-7168
  python3 e2b_replay.py --tape sweb-pytest-7168 --determinism 2
"""
import argparse
import json
import os
import re
import subprocess
import sys
import time
import urllib.request

TAPE_SERVICE = os.environ.get("TAPE_SERVICE", "http://localhost:28652")


def check_tape_service():
    try:
        with urllib.request.urlopen(f"{TAPE_SERVICE}/healthz", timeout=3) as r:
            if r.read().decode() != "ok":
                sys.exit("ERROR: tape service not healthy")
    except Exception as e:
        sys.exit(f"ERROR: cannot reach tape service: {e}")


def check_tape(tape_id):
    """确认磁带存在"""
    try:
        with urllib.request.urlopen(
            f"{TAPE_SERVICE}/internal/scripts/{tape_id}"
        ) as r:
            meta = json.loads(r.read())["meta"]
            print(f"  tape: {meta['id']}, nodes={meta['node_count']}")
            return meta
    except Exception:
        sys.exit(f"ERROR: tape {tape_id} not found. Import it first.")


def import_tape(tape_path):
    """导入磁带 JSON"""
    tape_id = os.path.basename(tape_path).replace(".tape.json", "")
    with open(tape_path, "rb") as f:
        data = f.read()
    req = urllib.request.Request(
        f"{TAPE_SERVICE}/internal/scripts",
        data=data,
        headers={"Content-Type": "application/json"},
        method="POST"
    )
    with urllib.request.urlopen(req, timeout=30) as r:
        meta = json.loads(r.read())
        print(f"  imported: {meta['id']}, nodes={meta['node_count']}")
    return tape_id


def import_sidecar(tape_id, sidecar_path):
    """导入侧车 JSON"""
    with open(sidecar_path, "rb") as f:
        data = f.read()
    req = urllib.request.Request(
        f"{TAPE_SERVICE}/internal/scripts/{tape_id}/tool-profile",
        data=data,
        headers={"Content-Type": "application/json"},
        method="PUT"
    )
    urllib.request.urlopen(req, timeout=30)
    print(f"  sidecar imported")


def extract_patch(output):
    """从沙箱输出提取 patch"""
    m = re.search(r'=== GIT DIFF BEGIN ===\n(.*?)\n=== GIT DIFF END ===', output, re.S)
    return m.group(1).strip() if m else ""


def extract_e2e(output):
    m = re.search(r'AGENT E2E: (\d+)ms', output)
    return int(m.group(1)) if m else 0


def extract_f2p(output):
    m = re.search(r'=== F2P TESTS ===\n(.*?)\n=== END F2P ===', output, re.S)
    if not m:
        return ""
    section = m.group(1)
    passed = re.findall(r'(\d+) passed', section)
    failed = re.findall(r'(\d+) failed', section)
    return f"{'/'.join(passed) or '0'} passed, {'/'.join(failed) or '0'} failed"


def run_replay_local(tape_id, instance):
    """本地 VM 回放"""
    vm_cmd = f"""
export PATH="/tmp/sweb-pytest-env/venv/bin:$PATH"
cd /app

mkdir -p ~/.config/opencode
cat > ~/.config/opencode/opencode.jsonc << 'OCEOF'
{{
  "$schema": "https://opencode.ai/config.json",
  "provider": {{
    "cassette": {{
      "npm": "@ai-sdk/openai-compatible",
      "name": "Cassette",
      "options": {{
        "baseURL": "{TAPE_SERVICE}/mode/replay/sessions/{tape_id}/{instance}/v1",
        "apiKey": "cassette-local"
      }},
      "models": {{ "GLM-5.3": {{ "name": "GLM 5.3" }} }}
    }}
  }},
  "model": "cassette/GLM-5.3"
}}
OCEOF

echo "=== replay: {tape_id} instance={instance} ==="
AGENT_START=$(date +%s%N)

opencode run --model cassette/GLM-5.3 "Fix the bug"

AGENT_END=$(date +%s%N)
echo "=== AGENT E2E: $(( (AGENT_END - AGENT_START) / 1000000 ))ms ==="

echo "=== F2P TESTS ==="
python -m pytest testing/io/test_saferepr.py -q 2>&1 | tail -3
echo "=== END F2P ==="

echo "=== GIT DIFF BEGIN ==="
git --no-pager diff
echo "=== GIT DIFF END ==="
"""
    result = subprocess.run(
        ["bash", "-c", vm_cmd],
        capture_output=True, text=True, timeout=1800
    )
    return result.stdout + result.stderr


def run_replay_e2b(tape_id, instance):
    """E2B 云回放"""
    from e2b import Sandbox

    sb = Sandbox(timeout=1800)
    try:
        # 配置
        sb.files.write("/root/.config/opencode/opencode.jsonc", json.dumps({
            "provider": {
                "cassette": {
                    "npm": "@ai-sdk/openai-compatible",
                    "options": {
                        "baseURL": f"{TAPE_SERVICE}/mode/replay/sessions/{tape_id}/{instance}/v1",
                        "apiKey": "cassette-local"
                    },
                    "models": {"GLM-5.3": {"name": "GLM 5.3"}}
                }
            },
            "model": "cassette/GLM-5.3"
        }))

        result = sb.commands.run(
            'opencode run --model cassette/GLM-5.3 "Fix the bug"',
            timeout=1800
        )
        # 跑 F2P
        f2p = sb.commands.run(
            "python -m pytest testing/io/test_saferepr.py -q 2>&1 | tail -3"
        )
        # 获取 git diff
        diff = sb.commands.run("git diff")
        output = result.stdout + "\n" + f2p.stdout + "\n"
        output += f"=== GIT DIFF BEGIN ===\n{diff.stdout}\n=== GIT DIFF END ==="
        return output
    finally:
        sb.close()


def replay_once(tape_id, backend, instance):
    """一次回放，返回结果摘要"""
    start = time.time()
    if backend == "e2b":
        output = run_replay_e2b(tape_id, instance)
    else:
        output = run_replay_local(tape_id, instance)

    return {
        "instance": instance,
        "e2e_ms": extract_e2e(output),
        "f2p": extract_f2p(output),
        "patch": extract_patch(output),
        "wall_s": time.time() - start,
        "raw": output,
    }


def verify_determinism(results):
    """验证多次回放的确定性"""
    if len(results) < 2:
        return False, "需要至少 2 次回放"

    patches = [r["patch"] for r in results]
    all_same = all(p == patches[0] for p in patches[1:])

    f2p_results = [r["f2p"] for r in results]
    f2p_same = all(f == f2p_results[0] for f in f2p_results[1:])

    e2e_times = [r["e2e_ms"] for r in results]
    e2e_spread = max(e2e_times) - min(e2e_times)

    return (all_same and f2p_same), {
        "patch_identical": all_same,
        "f2p_identical": f2p_same,
        "e2e_spread_ms": e2e_spread,
        "patches": [p[:100] + "..." if len(p) > 100 else p for p in patches],
        "f2p": f2p_results,
        "e2e_ms": e2e_times,
    }


def main():
    parser = argparse.ArgumentParser(description="E2B/VM sandbox replay")
    parser.add_argument("--tape", required=True)
    parser.add_argument("--backend", choices=["e2b", "local"], default="local")
    parser.add_argument("--determinism", type=int, default=1,
                        help="number of replay runs (2+ for determinism check)")
    parser.add_argument("--import-tape", help="path to tape JSON to import first")
    parser.add_argument("--import-sidecar", help="path to sidecar JSON to import")
    args = parser.parse_args()

    print(f"=== Replay: tape={args.tape} backend={args.backend} runs={args.determinism} ===")

    # 1. 检查磁带服务
    check_tape_service()

    # 2. 导入磁带（如果指定）
    if args.import_tape:
        import_tape(args.import_tape)
    if args.import_sidecar:
        import_sidecar(args.tape, args.import_sidecar)

    # 3. 确认磁带存在
    check_tape(args.tape)

    # 4. 回放
    results = []
    for i in range(args.determinism):
        instance = f"replay-{i+1}"
        print(f"\n--- run {i+1}/{args.determinism} ({instance}) ---")
        r = replay_once(args.tape, args.backend, instance)
        results.append(r)
        print(f"  E2E: {r['e2e_ms']}ms | F2P: {r['f2p']}")
        print(f"  patch: {len(r['patch'])}B")

    # 5. 确定性验证
    if args.determinism >= 2:
        print(f"\n=== Determinism Check ===")
        passed, detail = verify_determinism(results)
        print(f"  patch identical: {detail['patch_identical']}")
        print(f"  F2P identical:   {detail['f2p_identical']}")
        print(f"  E2E spread:      {detail['e2e_spread_ms']}ms")
        if passed:
            print(f"  ✓ DETERMINISTIC")
        else:
            print(f"  ✗ NOT DETERMINISTIC")

    print(f"\n=== Replay complete ===")


if __name__ == "__main__":
    main()
