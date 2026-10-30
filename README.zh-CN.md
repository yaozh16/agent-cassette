# AgentCassette

[English](README.md) | 简体中文

> 面向 Agent 集群负载测试的 MockLLM 测试基座：把 LLM 从不可控的外部依赖，变成精确可控、可编程的实验变量。
>
> A controllable MockLLM test base for agent cluster load testing — a unified LLM endpoint that forwards, records, replays, shapes, and perturbs traffic.

<img alt="AgentCassette 架构总览：SUT → 统一网关 → 核心能力 / 运行模式 / 数据与外部依赖" src="assets/images/agent-cassette-cover.svg" width="100%">

## 为什么需要 AgentCassette

构建或压测 Agent 集群时，LLM 往往是最难控制的一环：响应不可复现、异常路径难覆盖、成本与限流难追踪。AgentCassette 把这些都变成可编程、可观测的测试变量。

| 你关心的问题 | AgentCassette 能提供什么 |
|---|---|
| 想复用现有客户端，不想改 Agent 代码 | 提供 OpenAI / Anthropic 兼容端点，可在 forward、record、replay 之间一键切换，也可混合使用 |
| 需要一个测试能稳定复现 | 录制一次真实会话后即可反复回放同一响应；剧本数量增加时仍保持稳定匹配和低开销 |
| 想验证模型服务变慢、断连或报错时 Agent 的表现 | 注入重尾延迟、中途停顿、连接重置和错误码，专门覆盖异常路径 |
| 想控制回放节奏、模拟推理服务负载 | 提供 direct / model / recorded 三档整形：固定时延、模型化负载模拟、按录制时间戳回放；支持逐请求覆盖和运行期热调参 |
| 想在回放命中剧本时联动其他系统 | 匹配到剧本条目后可触发 Hook（当前支持执行白名单内的 CLI 命令，如 curl）；Hook 在匹配后、整形前执行，可随录制编排并在回放时自动触发 |
| 担心压测打垮上游或成本失控 | 提供限流、计费、账号池与配额管理 |
| 出问题后想快速定位 | 输出 chunk 级 NDJSON 日志，支持会话轨迹还原、自校准与漂移报告 |
| 想方便地管理和迁移测试数据 | 支持剧本导入、导出、删除，以及 TLS 传输和跨 Provider 转发 |

## 性能指标（release 构建实测）

数据由 [scripts/overhead_bench.py](scripts/overhead_bench.py) 本地实测，可一键复现（`python3 scripts/overhead_bench.py`）：

| 指标 | 实测 |
|---|---|
| 首 chunk 框架开销（HTTP + 匹配 + SSE 全链路，0 整形） | p50 **0.71ms** / p99 **1.03ms** |
| 匹配 + 路由开销（telemetry 推断） | p99 ≈ **0.02ms** |
| 定时精度（单流，目标间隔 5ms） | 误差 p99 **1.73ms** |
| 并发定时精度（100 并发） | 误差 p99 **5.09ms** |
| 100K token 前缀匹配 | 首 chunk p99 **47.3ms** |
| 并发吞吐（50 并发） | **739 req/s** |
| 千剧本并发回放（1000 个异构剧本） | **726 req/s** |

### 资源开销（release 实测，10K 回放请求）

数据由 [scripts/resource_bench.py](scripts/resource_bench.py) 实测：

| 指标 | 实测 |
|---|---|
| RSS 基线 / 峰值 | **8.4 / 14.8 MiB**（加压结束后稳定，无泄漏） |
| CPU（加压期占用 / 每请求） | ≈ **31%** 单核 / **0.39ms** |
| FD（基线 / 结束） | **10 / 10**（无增长） |
| 吞吐 | ≈ **809 req/s** |

复现：`python3 scripts/resource_bench.py`（前置 `cargo build --release`）。

## 快速开始

```bash
cargo build --release
cp config.example.toml config.toml
export DASHSCOPE_API_KEY=your_key   # 自建推理后端，也可换用其它 OpenAI 兼容 provider
./target/release/agent-cassette config.toml    # 前台运行（默认）
./target/release/agent-cassette -d config.toml # 后台运行
./target/release/agent-cassette status         # 查看后台实例状态
./target/release/agent-cassette stop           # 停止后台实例
```

默认配置 [config.example.toml](config.example.toml) 已内置 dashscope（自建推理后端）预设，切换 provider 只需修改 `proxy.provider` 段。

## 管理前端（可选部署）

独立二进制 `agent-cassette-web`（Rust BFF 托管 React 界面），与核心进程分离、可选择性部署；同样支持前台与后台运行：

```bash
# 构建 UI（首次）
cd web/ui && npm install && npm run build && cd ..
# 构建并启动（默认代理 http://127.0.0.1:8080，监听 127.0.0.1:8081）
cargo build --release -p agent-cassette-web
AGENT_CASSETTE_API=http://127.0.0.1:8080 ./target/release/agent-cassette-web        # 前台
AGENT_CASSETTE_API=http://127.0.0.1:8080 ./target/release/agent-cassette-web -d    # 后台
./target/release/agent-cassette-web status    # 查看后台实例状态
./target/release/agent-cassette-web stop      # 停止后台实例
```

浏览器打开 `http://127.0.0.1:8081` 即可管理服务组、策略、治理与遥测；监听地址默认仅本机，可用 `AGENT_CASSETTE_WEB_ADDR=0.0.0.0:8081` 覆盖供其它机器访问。前端只经控制面 API 交互，不含数据面逻辑；
web 仅反代 `/internal/*` 控制面路径（白名单），数据面保持仅本机直连，避免把 web 暴露为开放代理。
后台模式的 PID / 日志默认在 `data/agent-cassette.pid`、`data/agent-cassette.log`（web 为 `data/agent-cassette-web.pid`、`data/agent-cassette-web.log`），可通过 `--pid-file` / `--log-file` 覆盖。

## 使用手册

使用文档入口：[docs/manual/README.md](docs/manual/README.md)——快速开始 / 核心概念 / 配置参考 / API 参考 / 操作指南 / 故障排查。

## 文档入口

开发/合入前请先通读 [docs/architecture/06-coding-plan.zh.md](docs/architecture/06-coding-plan.zh.md)（编码计划：必读引导 + 已读确认清单），并按清单通读 `docs/architecture/` 下全部文档：

| 文档 | 内容 |
|---|---|
| [01-project_target.zh.md](docs/architecture/01-project_target.zh.md) | 项目目标、场景、需求与约束 |
| [02-C4-graphs.zh.md](docs/architecture/02-C4-graphs.zh.md) | C4 架构图（含 02-c4-graphs/ 全部组件图） |
| [03-code-layout-design.zh.md](docs/architecture/03-code-layout-design.zh.md) | 代码布局与编码约定 |
| [04-usecases.zh.md](docs/architecture/04-usecases.zh.md) | 关键用例与里程碑 |
| [05-roadmap.zh.md](docs/architecture/05-roadmap.zh.md) | 编码路线图与 Provider 配置 |
| [07-runtime-state-persistence.zh.md](docs/architecture/07-runtime-state-persistence.zh.md) | 运行时配置持久化设计（ControlState） |
| [09-egress-replay-roadmap.zh.md](docs/architecture/09-egress-replay-roadmap.zh.md) | 全出口确定性回放：场景清单与风险登记（暂缓决策记录） |
| [10-replay-session-lock.zh.md](docs/architecture/10-replay-session-lock.zh.md) | 回放锁带：游标按序匹配设计 |
