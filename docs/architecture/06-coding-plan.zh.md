# 编码计划（Coding Plan）

>本文档：面向开发团队的编码实施计划。**开工前必须通读 `docs/architecture/` 全部文档**（见第 0 节阅读引导、阅读自检与已读确认清单），按第 2 节迭代推进，遵守第 1 节编码约定。边界：本文档是实施计划与阅读引导，不重复架构设计细节，设计语义以被引用的各文档为准。

## 0. 开工前必读（阅读引导）

编码前必须**通读** `docs/architecture/` 下全部文档，并按清单自检，全部通过才允许开工。建议按下列顺序阅读：

| 顺序 | 文档 | 内容概要 | 必须掌握的信息 |
|---|---|---|---|
| 1 | [01-project_target.zh.md](01-project_target.zh.md) | 项目目标、S1/S2/S3 场景、FR-01~15、质量/性能需求、约束 | 核心约束：测量有效性第一、无状态匹配与 Agent 零侵入、数据面打点一次做对、范围边界（负载发生器由外部控制面承担） |
| 2 | [02-C4-graphs.zh.md](02-C4-graphs.zh.md) | C4 架构图索引页 | 先建立 Context/Container 两层全局视图，再进入组件层 |
| 3 | [02-c4-graphs/README.md](02-c4-graphs/README.md) 及目录下**全部** puml/png | 8 个容器的组件图 + 回放延迟整形子图（`03-component-05-replay-01-latency-schedule`） | 自己负责的容器内部组件、对外依赖与相邻容器关系；回放整形器内部模型 |
| 4 | [03-code-layout-design.zh.md](03-code-layout-design.zh.md) | `src/` 布局、模块与目录映射、config 组装、测试约定 | 每个目录对应一个模块；mod.rs/lib.rs 仅声明导出；config 嵌套不扁平化；测试最小单元是 container 功能 |
| 5 | [04-usecases.zh.md](04-usecases.zh.md) | 用例 UC-01~15、里程碑 M1~M4 | 本迭代对应的 UC、依赖链与验收条件 |
| 6 | [05-roadmap.zh.md](05-roadmap.zh.md) | 迭代 I0~I5、团队分工、并行性判断、Provider 连接配置 | 本团队所属迭代、接口冻结节点、deepseek/dashscope 预设（环境变量已就绪） |

### 阅读自检（逐条确认）

- 能画出自己负责容器的组件图：说出内部组件、对外接口与相邻容器；
- 能复述本迭代对应的 UC 及其验收条件（来自 04）；
- 能指出自己的模块对应 03 布局中的哪个目录，以及采用什么接口 / config / factory 形态；
- 能复述第 1 节编码约定清单（AGENTS.md 与 03 的硬性要求）；
- 读过全部组件图（含延迟整形子图），而不是只看索引页。

### 已读确认清单（强制）

开工前逐条勾选，**未全部勾选不得开工/合入**；合入时在 PR 描述中附勾选结果（模板见 `.github/PULL_REQUEST_TEMPLATE.md`）。

- [ ] 已通读 01-project_target.zh.md：能复述核心约束（测量有效性、无状态匹配与 Agent 零侵入、数据面打点一次做对、范围边界）
- [ ] 已通读 02-C4-graphs.zh.md 与 02-c4-graphs/ 下全部组件图（含延迟整形子图）：能画出自己负责容器的组件图
- [ ] 已通读 03-code-layout-design.zh.md：能指出自己的模块对应目录，及接口 / config / factory 形态
- [ ] 已通读 04-usecases.zh.md：能复述本迭代对应的 UC（UC-01~15）及其验收条件
- [ ] 已通读 05-roadmap.zh.md：能说出本迭代（I0~I5）接口冻结节点与 provider 预设（deepseek / dashscope）
- [ ] 已确认遵守第 1 节编码约定与 AGENTS.md（目录=模块、container 级 e2e 无 Mock、`cargo build --release`、commit 规范）

## 1. 编码约定核对清单（引用 AGENTS.md / 03-code-layout）

- 模块路径与目录一一对应（`{A}/{B}/{C}.rs`），每个目录有 mod.rs；mod.rs/lib.rs 仅声明与导出（`mod` + `pub use`），业务实现放独立子文件；
- 单文件超过 500 行或单目录超过 7 个文件时强制拆分；
- 同一抽象的多实现采用 interface + config 结构体 + factory 模式；谨慎 export，严禁不必要导出；
- 配置不扁平化：上层 config 只嵌入子模块 config，每个子模块配置封装在自己的 config.rs；
- 测试：不写模块层级以下的单元测试，测试最小单元是 container 功能；只写**禁止任何 Mock** 的真实端到端回归测试（`tests/`，真实进程/真实端口）；
- 编译：使用 `cargo build --release`；**禁止 `cargo check`**；
- 提交：commit 前缀 `doc/fix/refactor/feat/test` 等，message 用 bullet 风格保存关键信息，附 `Co-Authored-By: gpt-5.6-sol`；提交前执行 `cargo fmt`。

## 2. 迭代计划（对齐 05-roadmap 与 04 里程碑）

| 迭代 | 目标 | 用例 | 主要容器 | 建议团队 | 出口条件（e2e） |
|---|---|---|---|---|---|
| I0 | 工程地基：契约冻结 + 目录骨架 | — | common | 接口委员会/牵头人 | `cargo build --release` 通过；契约往返序列化冒烟通过 |
| I1 | M1 转发与剧本生产链路 | UC-01~04 | gateway、proxy、recorder、script_store、telemetry | A/B/D | 端点 → 转发 → 录制 → 剧本入库 → 打点全链路导出 |
| I2 | M2 回放压测 | UC-05~07 | replay、gateway、telemetry | C/A/D | ≥1,000 并发确定性回放，定时误差自度量 |
| I3 | M3 动态控制面与模型化整形 | UC-08/09 | control/runtime、gateway、proxy、replay | D/A/C | 热调参不断流；负载感知整形生效 |
| I4 | M3 进阶闭环 | UC-10~13 | proxy、recorder、control/account、telemetry | A/B/D | UC-10~13 各自容器级回归通过 |
| I5 | M4 服务组隔离 | UC-14/15 | control/group、gateway、script_store、recorder、telemetry | D/A/B | 同端口多组以不同模式并存、组级热调隔离、组录制同步回全局、删除组不伤全局 |

## 3. 每个迭代的标准工作流

1. **接口冻结（迭代首周）**：接口委员会（牵头人）冻结本迭代涉及的对外 trait + config schema，登记契约版本；变更走版本化 + 影响面评估。
2. **并行实现（各队按 05 分工）**：只依赖已冻结接口，跨容器不阻塞；共享模块（common、script_store、telemetry ingest）单队负责。
3. **集成联调（迭代末 1~2 周）**：集中联调、补齐打点字段、对齐时间戳与会话关联 ID。
4. **e2e 回归与门禁**：执行该迭代出口条件的容器级 e2e（`tests/`，真实进程/端口，禁止 Mock）；通过后才进入下一迭代主链路，非阻塞模块可提前并行。
5. **提交与评审**：按第 1 节提交规范；关键接口与契约变更需评审并同步更新相关文档。

## 4. 每迭代交付物清单

- 接口/契约变更记录（版本化）；
- 对应容器实现（严格按 03 布局落文件）；
- 该迭代出口条件的 e2e 用例（`tests/`）；
- 打点字段定义（对齐 UC-04 全量打点与会话关联）；
- 受影响文档的同步更新（03/04/05）。

## 5. 风险与提醒（详见 05-roadmap）

- **契约漂移**：冻结后变更走版本化 + 影响面评估，接口委员会把关；
- **e2e 真实 Provider**：经启动配置 `api_base` + `api_key_env`（deepseek / dashscope 预设，环境变量已就绪），不依赖自建部署、禁止 Mock；
- **定时精度**：尽早引入自校准（UC-12）测量自身误差，避免测量有效性被污染；
- **并行冲突**：按容器分支 + 接口先行，共享模块单点负责，合并窗口集中在联调期。
