# 编码路线图（Roadmap）

>本文档：从瀑布式阶段推进与多团队迭代分工角度，给出推荐的编码实施路线（非强制）。每个迭代定义入口/出口条件与步骤的可并行性粗略判断，作为排期与分工参考。边界：本文档不替代 04-usecases 的用例基线，具体排期、团队归属与步骤粒度由实施时调整。

## 1. 总体策略

- **接口先行，契约冻结**：先定义并冻结 `common/contracts` 与各容器对外接口（trait + config + factory），实现方只依赖接口——这是多团队并行的前提。
- **垂直切片交付**：每个迭代交付一条可运行链路（对齐 M1/M2/M3），不做横向分层切。
- **瀑布式门禁**：迭代有入口（上游依赖完成）与出口（容器级 e2e 回归通过）；主链路未达标不进入下一迭代，非阻塞模块可提前并行。
- **多团队按容器分工**：所有权明确、共享模块单点负责，避免并行冲突；各团队在迭代内自迭代。

## 2. 团队划分建议（3~4 队）

| 团队 | 负责范围 |
|---|---|
| Team A 接入与转发 | gateway、proxy（forward / provider / trajectory） |
| Team B 剧本与录制 | recorder、script_store、control/script |
| Team C 回放引擎 | replay（matcher / engine / shaping / fault） |
| Team D 控制与观测 | control/runtime、control/account、telemetry、common/telemetry |

公共模块（`common/contracts`、`common/helpers`）由接口委员会（或指定牵头人）先行冻结；e2e 回归测试按迭代轮值，联调集中在迭代末。

## 3. 迭代计划

### Iteration 0：工程地基（契约与骨架）

- **目标**：可编译骨架 + 数据契约冻结，为所有并行实现提供接口基线。
- **步骤**：按 03-code-layout 建目录骨架 → `common/contracts`（protocol / script / telemetry / request）→ `common/helpers`（time / error / serde）→ 测试与 CI 骨架。
- **并行性**：低。契约可拆 4 个子任务并行，但 schema 风格需统一；骨架由一人完成。
- **出口条件**：`cargo build --release` 通过；契约类型往返序列化的 e2e 冒烟通过；契约版本化机制就绪。
- **门禁**：后续迭代依赖本迭代冻结的契约；变更走版本化 + 影响面评估。

### Iteration 1（M1）：转发与剧本生产链路

- **目标**：打通"统一端点 → 真实转发 → 会话录制 → 剧本入库 → 打点导出"（UC-01~04），产出回放所需剧本源。
- **入口**：Iteration 0 契约冻结。
- **步骤与并行性**：
  1. [串行] gateway 最小端点（监听 / 协议解析 / 路由骨架）——Team A
  2. [依赖 1] proxy 转发链路（forward + OpenAI 兼容 Provider 适配 + SSE 维持，初版预设 deepseek / dashscope，见附录）——Team A
  3. [与 2 可并行] recorder 会话录制 + trajectory（等轨迹接口冻结后对接）——Team B
  4. [与 2 可并行] script_store 文件存储 + schema 校验 + 剧本构建——Team B
  5. [全程并行] telemetry 最小 ingest/导出 + common 打点传输——Team D
- **出口条件（e2e）**：SUT → 端点 → 真实 MaaS → 录制 → 剧本入库；打点全链路可导出。Provider 连接经启动配置（`api_base` + `api_key_env`）指向可用服务（见附录），无需自建部署；禁止 Mock。

### Iteration 2（M2）：回放压测

- **目标**：纯 mock 确定性回放 + 直接指标整形 + 扰动注入（UC-05~07）。
- **入口**：Iteration 1 剧本产出 + 剧本 schema 稳定。
- **步骤与并行性**：
  1. [串行] replay script 加载 + matcher（先 exact/prefix，接口可插拔）——Team C
  2. [依赖 1] replay engine（确定性 + 种子控制）——Team C
  3. [与 2 可并行] shaping 直接指标（TTFT/TPOT 计划器，接口先行）——Team C/D
  4. [与 2/3 可并行] fault 注入（重尾 / mid-stream / reset）——Team C
  5. [并行] gateway 增加回放档路由——Team A
  6. [并行] telemetry 补充匹配 / 整形打点——Team D
- **出口条件（e2e）**：≥1,000 并发剧本驱动回放，行为确定可复现；定时误差自度量。

### Iteration 3（M3 前半）：动态控制面与模型化整形

- **目标**：运行中热调参 + 负载感知容量耦合整形（UC-08/09）。
- **入口**：Iteration 2 数据面接口稳定。
- **步骤与并行性**：
  1. [并行] control/runtime（配置 API / 策略管理 / 存储 / 下发）——Team D
  2. [并行，按容器] 数据面热更新接入（gateway / proxy / replay 各自容器内做）——A/C/D
  3. [并行] model 化整形（queue / kv / prefix / pd）接入 shaping 接口——Team C
- **出口条件（e2e）**：运行中改整形参数 / 切档位不断流；负载上升可观察到延迟变化。

### Iteration 4（M3 后半）：进阶闭环

- **目标**：混合整形、剧本跨 Provider 管理、自校准保真度、账号治理（UC-10~13）。
- **入口**：Iteration 3 完成主链路。
- **步骤与并行性**：各用例基本独立（不同容器），可全并行：
  - 混合整形（proxy + shaping 组合）——Team A/C
  - 剧本跨 Provider 管理（format / version）——Team B
  - 自校准与保真度报告（基于打点 + 真实链路对照）——Team D
  - 账号池与治理（低优先级，初期单账号/静态配置）——Team D
- **出口条件（e2e）**：UC-10~13 各自容器级回归通过。

#### Iteration 4b（M3 增强）：探针同步回放（UC-16）

- **目标**：replay-proxy——剧本内容 + 真实时序门控（sync / async 两档），不改既有回放接口语义。
- **入口**：Iteration 2 回放链路 + Iteration 1 Provider 通路。
- **步骤与并行性**：
  1. [串行] `LatencyShaper::plan` 返回 `ResponsePlan::{Timed, Probe}`，direct/model/recorded 机械适配——Team C
  2. [依赖 1] `replay/probe`：ProbeClient 端口 + sync 门控 + 测量打点——Team C
  3. [并行] proxy 实现 ProbeClient（透明转发 + 计时，不录制）——Team A
  4. [并行] 路由/策略：`replay-proxy` 模式、`probe` 策略段、main 接线——Team A/D
- **出口条件（e2e）**：真实 Provider 下 sync 首包 ≥ 真实 TTFT；async 不门控；`replay.probe` 四时间点有序。

### Iteration 5（M4）：服务组与多组隔离

- **目标**：模式以路径共存、服务组提供配置 / 剧本隔离，支撑同进程多 cohort 并行对照（UC-14/15）。
- **入口**：Iteration 1~4 链路与动态控制面稳定。
- **步骤与并行性**：
  1. [串行] 端点路径契约：`/mode/<mode>/<protocol-suffix>` 与 `/groups/<group>/<mode>/<protocol-suffix>`，协议后缀与协议层绑定（当前 `v1/chat/completions`）——Team A
  2. [依赖 1] gateway 两级路由改造：group 解析 → mode 分发 → 协议处理器；GroupRegistry 取代全局单例——Team A
  3. [与 2 可并行] control/group：组 CRUD、组级策略热调、组剧本候选管理 API——Team D
  4. [与 2/3 可并行] script_store 多根支持：组目录（创建复制全局）+ 全局 master；录制组→全局同步——Team B
  5. [并行] 遥测事件增加 group 字段（默认组为 default）——Team D
  6. [并行] 模式启用开关（`gateway.router.enabled_modes`，未启用路径 404）——Team A
- **出口条件（e2e）**：同端口两组以不同模式并存互不影响；组级热调参隔离生效；组内录制同步回全局；组删除后全局剧本完好。

## 4. 并行性判断规则（粗略）

- **可并行**：不同容器、仅依赖已冻结接口的工作；同一迭代内各队可同时开工。
- **串行门禁**：公共契约 → 实现；proxy 轨迹输出接口 → recorder 消费；剧本入库 → 回放加载；数据面接口 → 控制面下发。
- **节奏建议**：迭代首周冻结该迭代涉及的对外接口（trait + config schema），随后各队并行实现，迭代末 1~2 周集中联调与 e2e。
- **共享模块**（common、script_store 读写、telemetry ingest）单队负责，其他队只通过接口依赖。

## 5. 迭代与里程碑对照

| 迭代 | 里程碑 | 用例 | 主要容器 | 并行度 |
|---|---|---|---|---|
| I0 | — | — | common | 低（契约先行） |
| I1 | M1 | UC-01~04 | gateway、proxy、recorder、script_store、telemetry | 中（3 队并行） |
| I2 | M2 | UC-05~07 | replay、gateway、telemetry | 中 |
| I3 | M3 | UC-08/09 | control/runtime、gateway、proxy、replay | 中 |
| I4 | M3 | UC-10~13 | proxy、recorder、control/account、telemetry | 高（独立并行） |
| I4b | M3 | UC-16 | replay（probe/shaping）、proxy、gateway | 中（C/A 两队在接口冻结后并行） |
| I5 | M4 | UC-14/15 | control/group、gateway、script_store、recorder、telemetry | 中 |

## 6. 风险与对策

- **契约漂移**：冻结后变更走版本化 + 影响面评估；接口委员会把关。
- **e2e 依赖真实 Provider**：通过启动配置（`api_base` + `api_key_env`）指向可用 Provider，密钥只从环境变量读取、不落盘；禁止 Mock，不依赖自建部署。
- **定时精度**：依赖 OS/硬件，尽早引入自校准（UC-12）测量自身误差。
- **并行冲突**：按容器分支 + 接口先行；共享模块单点负责；合并窗口集中在联调期。

## 7. 附录：初版 Provider 连接配置

e2e 与日常运行都不依赖自建部署：Provider 连接通过启动配置提供，初版直接采用 `~/.config/xiaoo/config.toml` 的 `[llm]` 段中已配置好的连接（provider / model / api_base / api_key_env，密钥只从环境变量读取）。初版内置两个预设：

**dashscope（默认，自建推理服务后端，OpenAI 兼容协议，非阿里云 DashScope）**

```toml
[proxy.provider]
provider = "dashscope"
model = "GLM-5.2"
api_base = "http://113.46.219.251:8080/v1"
api_key_env = "DASHSCOPE_API_KEY"
```

**deepseek（备选）**

```toml
[proxy.provider]
provider = "deepseek"
model = "deepseek-v4-flash"
api_base = "https://api.deepseek.com/"
api_key_env = "DEEPSEEK_API_KEY"
```

- `api_base`：Provider 基础地址（base_url）；`api_key_env`：环境变量名，实际密钥从该环境变量读取，不写入配置文件；
- 默认生效组对齐 `~/.config/xiaoo/config.toml` 当前启用项（dashscope / GLM-5.2），deepseek 作为内置备选；openrouter / zhipu 等可后续按同一形态扩展；
- 两个预设均为 OpenAI 兼容协议，因此初版只需一个 ProviderAdapter，deepseek / dashscope 仅是配置预设，无需各自实现；
- 上述 `api_key_env` 对应的环境变量（`DASHSCOPE_API_KEY` / `DEEPSEEK_API_KEY` 等）在当前环境已配置，e2e 可直接使用；
- 初版支持单 Provider 直连（对应 UC-01 前置"单账号直连"），账号池与多 Provider 治理（UC-13）后续扩展；
- 该配置对应代码布局中 `proxy/provider/config.rs`（ProviderConfig），遵循"上层 config 只嵌入子模块 config"的约定。
