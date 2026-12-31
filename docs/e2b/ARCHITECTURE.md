# E2B 沙箱录制/回放架构

## 拓扑

```
外部（持久化）
┌─────────────────────────────────────────────────┐
│  磁带服务（agent-cassette）                       │
│  ├── 28652: 网关 API（录制/回放/遥测）           │
│  ├── 8081: Web UI                               │
│  └── volume: 磁带 + 侧车 + 遥测                  │
└───────────────────────┬─────────────────────────┘
                        │ HTTP（沙箱 → 磁带服务）
        ┌───────────────┼───────────────┐
        │               │               │
┌───────▼──────┐ ┌─────▼────────┐ ┌────▼─────────┐
│ 沙箱 1        │ │ 沙箱 2        │ │ 沙箱 N        │
│ (microVM)    │ │ (microVM)    │ │ (microVM)    │
│              │ │              │ │              │
│ ┌──────────┐ │ │              │ │              │
│ │ AcTrail  │ │ │              │ │              │
│ │ (eBPF)   │ │ │              │ │              │
│ ├──────────┤ │ │              │ │              │
│ │ OpenCode │ │ │              │ │              │
│ │  agent   │ │ │              │ │              │
│ ├──────────┤ │ │              │ │              │
│ │ Python   │ │ │              │ │              │
│ │ 任务源码  │ │ │              │ │              │
│ └──────────┘ │ │              │ │              │
│ (ephemeral)  │ │ (ephemeral)  │ │ (ephemeral)  │
└──────────────┘ └──────────────┘ └──────────────┘
  用完即销毁       用完即销毁       用完即销毁
```

## 核心原则

| 组件 | 位置 | 生命周期 | 职责 |
|---|---|---|---|
| 磁带服务 | 外部 | 持久 | 存磁带、匹配请求、回放响应、遥测 |
| 沙箱 | E2B/microVM | 一次性 | 跑 agent + 执行工具 + AcTrail 观测 |
| 磁带 | 磁带服务 | 持久 | LLM 决策序列（录制的对话） |
| 侧车 | 磁带服务 | 持久 | AcTrail 行为数据（进程/文件/工具） |

## 录制流程

```
1. spawn 沙箱（从模板）
2. 在沙箱内：
   a. 启动 actraild（eBPF 守护进程）
   b. 准备任务环境（源码 + 依赖）
   c. 启动 OpenCode（baseURL → 磁带服务录制端点）
   d. agent 开始工作（真实 LLM + 真实工具执行）
   e. AcTrail 捕获所有进程/文件/网络事件
3. agent 完成
4. 从沙箱导出：
   a. 磁带（磁带服务自动录制）
   b. 侧车（actrail-capture API）
   c. F2P 测试结果
   d. git diff（agent 的 patch）
5. 销毁沙箱
```

## 回放流程

```
1. spawn 沙箱（从同一模板）
2. 在沙箱内：
   a. 准备任务环境（与录制时一致）
   b. 启动 OpenCode（baseURL → 磁带服务回放端点）
   c. agent 按磁带工作（零 LLM，纯磁带驱动）
   d. 工具真实执行
3. agent 完成
4. 验证：
   a. F2P 测试全过
   b. git diff 与录制时逐字节一致
5. 销毁沙箱
```

## E2B 模板内容

```dockerfile
# e2b/template（等价于 Dockerfile，用于创建沙箱快照）
FROM ubuntu:22.04

# Python 3.9（SWE-bench 任务需要）
RUN apt install python3.9 python3.9-venv git curl

# OpenCode
RUN curl -fsSL https://opencode.ai/install | bash

# AcTrail（eBPF 观测）
RUN # 安装 actraild + actrailctl + actrailweb

# 基础工具
RUN apt install build-essential
```

## 网络配置

沙箱需要访问磁带服务：
- E2B 云: `https://你的磁带服务地址:28652`
- 本地测试: `http://宿主机IP:28652`（QEMU NAT 或 colima bridge）

磁带服务需要被沙箱访问：
- 云部署: 公网 IP + 域名
- 本地: 端口映射 + 网络桥接
