#!/usr/bin/env bash
# E2B 沙箱模板初始化脚本（在 microVM 内执行）
# 安装: Python 3.9 + OpenCode + AcTrail + 基础工具
set -eu

echo "=== 沙箱环境初始化 ==="

# 1. 基础工具
apt-get update -qq
apt-get install -y --no-install-recommends \
    git curl wget unzip ca-certificates \
    build-essential

# 2. Python 3.9（SWE-bench 任务需要）
if ! command -v python3.9 &>/dev/null; then
    apt-get install -y software-properties-common
    add-apt-repository -y ppa:deadsnakes/ppa
    apt-get update -qq
    apt-get install -y python3.9 python3.9-venv python3.9-dev
fi
python3.9 --version

# 3. OpenCode
if ! command -v opencode &>/dev/null; then
    curl -fsSL https://opencode.ai/install | bash
fi
opencode --version

# 4. AcTrail（eBPF 观测）
if ! command -v actraild &>/dev/null; then
    # AcTrail 安装（从源码或预编译包）
    # 具体安装方式取决于 AcTrail 的分发方式
    echo "Installing AcTrail..."
    # 方式 A: 预编译二进制
    # curl -L https://github.com/xxx/actrail/releases/latest/download/actrail-linux-arm64.tar.gz | tar xz -C /usr/local/bin
    # 方式 B: 从源码编译
    # git clone https://github.com/xxx/actrail && cd actrail && make install
    echo "AcTrail installation placeholder（根据实际分发方式替换）"
fi

# 5. 创建工作目录
mkdir -p /app /task /output

echo "=== 初始化完成 ==="
echo "Python: $(python3.9 --version)"
echo "OpenCode: $(opencode --version 2>/dev/null || echo 'not found')"
echo "AcTrail: $(actraild --version 2>/dev/null || echo 'not found')"
