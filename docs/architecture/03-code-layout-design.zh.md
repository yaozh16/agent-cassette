# 代码布局

<!--
本文档：定义 src/ 代码目录结构与进程内模块分层，落实模块与目录一一映射、config 嵌套组装、接口级依赖等布局约定。
边界：本页只描述布局与边界，不含具体实现细节。
-->

> 布局约定（与 AGENTS.md 一致）：
> - 模块路径与目录一一对应（`{A}/{B}/{C}.rs`）；每个目录必须有 `mod.rs`，仅作声明与导出入口（`mod` + `pub use`），业务实现放独立子文件。
> - 单文件超过 500 行或单目录超过 7 个文件时强制拆分。
> - 同一抽象的多实现采用 interface + config 结构体 + factory 模式；上层 config 只嵌入子模块 config，不做字段扁平化。
> - 模块间仅依赖接口（依赖倒置），公共逻辑下沉 `common/`；谨慎 export。

```text
src/
├── lib.rs                    # crate 入口，pub use 各模块对外接口
├── config.rs                 # AppConfig、TOML 模板与 section 注册表
├── workload/                 # 沙箱生命周期测量、负载回放与任务管理
│   ├── api/                  # REST 请求和响应
│   ├── dataset/              # 数据集、轨迹和负载池
│   ├── job/                  # 任务模板、计划、分片调度、队列和恢复
│   │   └── lifecycle/        # 生命周期任务模板、阶段同步和逐请求测量
│   ├── prewarm/              # Job 级轨迹预热策略、共享步骤与独立游标
│   ├── runtime/              # AgentENV 连接与托管
│   ├── execution/            # 沙箱生命周期、命令编码和回放
│   ├── observation/          # 实时进度、资源和报告
│   └── storage/              # 资源、任务与结果持久化
│       ├── jobs.rs           # Job 元数据数据库与历史任务清理
│       └── store.rs          # 资源目录和任务明细文件
├── tool/                     # 工具调用录放
│   ├── config.rs             # 组合协议和 trace 配置
│   ├── factory.rs            # 连接执行端口、trace 存储和会话服务
│   ├── contracts/            # 工具请求、响应流与真实执行端口
│   ├── protocol/             # E2B 请求转发与 Connect 事件流
│   │   └── resource/         # 各实例的 PID、文件监听器 ID 与协议字段绑定
│   ├── trace/                # 调用内容、分段时序与完整性；控制面保留目录查询接口
│   ├── record/               # 在真实响应流上记录事件
│   ├── replay/               # 实例内匹配与响应定时
│   ├── driver/               # 主动调度、取消与结果统计
│   └── service/              # HTTP 入口与会话生命周期
├── bootstrap/                # 进程组合根，仅负责装配进程内模块
│   ├── mod.rs                # ServerBootstrap 导出
│   ├── server.rs             # 服务启动生命周期与控制面装配
│   ├── recording.rs          # 剧本仓库、Recorder 与更新 sink 装配
│   ├── policy_state.rs       # 默认组策略与接入开关的启动种子、持久状态装载
│   ├── routing.rs            # Upstream、Proxy、Replay 与 GroupRouter 接线
│   └── forward_backend.rs    # Proxy 到 Gateway LlmBackend 端口适配
├── common/                   # 共享基础层（契约/工具/打点传输）
│   ├── mod.rs                # common 声明与导出
│   ├── config/               # 配置自管理契约
│   │   ├── mod.rs            # 配置模块导出
│   │   ├── trait_impl.rs     # Config trait（from_json/to_json/schema/validate，零 section 感知）
│   │   └── section.rs        # SectionSpec：config 与 section 路径的唯一映射点
│   ├── contracts/            # 跨模块共享数据契约
│   │   ├── mod.rs            # 数据契约导出
│   │   ├── hook/             # 可持久化 Hook 数据契约
│   │   │   ├── mod.rs        # HookOperation / HookPlan 契约导出
│   │   │   ├── operation.rs  # HookOperation：带 kind/version/payload 的可序列化执行描述
│   │   │   └── plan.rs       # HookPlan / ScheduledHookOperation：剧本级目标 step 序列
│   │   ├── protocol/         # LLM 协议类型
│   │   │   ├── mod.rs        # 协议类型导出
│   │   │   ├── request.rs        # LLM 请求类型
│   │   │   ├── response.rs       # LLM 响应类型
│   │   │   ├── sse.rs            # SSE chunk 与流式事件
│   │   │   └── tool_call.rs      # 工具调用类型
│   │   ├── script/           # 剧本数据结构
│   │   │   ├── mod.rs        # 剧本结构导出
│   │   │   ├── script.rs         # 剧本及版本元数据
│   │   │   ├── node.rs           # 剧本节点与匹配键
│   │   │   ├── response_data.rs  # 录制响应及时间戳
│   │   │   └── hook_mapping.rs   # request → optional HookOperation 持久化映射
│   │   ├── telemetry/        # 遥测事件类型
│   │   │   ├── mod.rs        # 遥测事件导出
│   │   │   └── event.rs          # 遥测事件类型
│   │   └── request/          # 规范化请求表示
│   │       ├── mod.rs        # 规范化请求导出
│   │       └── normalized.rs     # 规范化请求表示
│   ├── helpers/              # 通用工具集
│   │   ├── mod.rs            # 工具集导出
│   │   ├── time/             # 计时与时钟抽象
│   │   │   ├── mod.rs        # 时间工具导出
│   │   │   └── clock.rs          # 高精度计时与时钟抽象
│   │   ├── error/            # 统一错误类型
│   │   │   ├── mod.rs        # 错误类型导出
│   │   │   └── error.rs          # 统一错误类型
│   │   └── serde/            # 序列化辅助
│   │       ├── mod.rs        # 序列化辅助导出
│   │       └── serde_helpers.rs  # 自定义序列化逻辑
│   ├── hook_execution/       # HookOperation 公共执行端口与可插拔实现
│   │   ├── mod.rs            # HookExecution 接口与工厂导出
│   │   ├── config.rs         # HookExecutionConfig，仅组合各实现 Config
│   │   ├── interface.rs      # HookExecution trait：执行已反序列化 HookOperation
│   │   ├── factory.rs        # 按 operation kind 构造并隐藏具体实现
│   │   └── cli/              # CLI Execute 实现
│   │       ├── mod.rs        # CLI Execute 内部声明与导出
│   │       ├── config.rs     # CliExecuteConfig：程序、权限、超时与输出限制
│   │       ├── operation.rs  # CLI payload 强类型反序列化与校验
│   │       └── executor.rs   # 子进程执行实现；curl 只是可执行命令之一
│   └── telemetry/            # 打点传输（上报 telemetry 模块）
│       ├── mod.rs            # TelemetrySink trait 导出
│       ├── config.rs         # SinkConfig
│       └── sink.rs           # 批量上报实现（发往 telemetry/ingest）
├── gateway/                  # 统一接入网关
│   ├── mod.rs                # Gateway 对外接口导出
│   ├── config.rs             # GatewayConfig，仅组合子模块 Config
│   ├── server.rs             # Gateway 生命周期、监听绑定与共享依赖
│   ├── routes.rs             # 数据面/控制面路由表与 LLM 请求准备
│   ├── transport/            # HTTP/HTTPS 监听与 TLS 终止
│   │   ├── mod.rs            # Listener trait, ListenerFactory
│   │   ├── config.rs         # TransportConfig
│   │   ├── http.rs           # HTTP 监听器
│   │   └── https.rs          # HTTPS 监听器（TLS 终止）
│   ├── protocol/             # LLM 协议解析与 SSE 装配
│   │   ├── mod.rs            # ProtocolAdapter trait, ProtocolFactory
│   │   ├── config.rs         # ProtocolConfig
│   │   ├── llm.rs            # 标准 LLM API 解析
│   │   └── sse.rs            # SSE 流式事件装配
│   ├── router/               # 模式路由与服务组两级路由
│   │   ├── mod.rs            # ModeRouter/GroupRouter trait, RouterFactory
│   │   ├── config.rs         # RouterConfig 和五个入口的启用开关 ModeEnable
│   │   ├── mode.rs           # 模式路由（转发/回放）
│   │   └── group.rs          # 服务组两级路由（group → mode → protocol，默认组回落）
│   ├── auth/                 # 鉴权与账户级限流
│   │   ├── mod.rs            # Auth trait, AuthFactory
│   │   ├── config.rs         # AuthConfig
│   │   └── limiter.rs        # 鉴权与账户级限流
│   ├── control/              # 控制面 REST API
│   │   ├── mod.rs            # ControlApi trait, ControlApiFactory
│   │   ├── config.rs         # ControlConfig
│   │   ├── api.rs            # 策略、服务组与剧本 HTTP 入口
│   │   ├── observation.rs    # 会话聚合、事件筛选与组内副本查询
│   │   ├── settings.rs       # 治理、采集、校准与 VCR 设置
│   │   └── resources/        # 共享资源 HTTP 入口
│   │       ├── mod.rs        # 声明和导出
│   │       ├── profile.rs    # 资产画像与行为 sidecar
│   │       └── upstreams.rs  # 上游连接管理
│   └── telemetry/            # 接入打点
│       ├── mod.rs            # EdgeTelemetry trait
│       ├── config.rs         # EdgeTelemetryConfig
│       └── emitter.rs        # 打点发射（复用 common 传输）
├── upstream/                 # UpstreamService：运行时上游连接唯一管理面
│   ├── mod.rs                # UpstreamService 与安全数据结构导出
│   ├── config.rs             # UpstreamConfig，仅组合准入、探针与存储子模块 Config
│   ├── model.rs              # 注册输入、脱敏记录、凭据来源与解析结果
│   ├── service.rs            # 注册/替换/删除/默认选择/模型解析；写入前强制探测
│   ├── probe.rs              # 携带真实凭据读取 Provider 模型目录并计时，HTTPS 信任内置公共根证书与系统根证书
│   └── storage.rs            # 运行时目录下的私有 catalog 原子持久化（Unix 0600）
├── proxy/                    # 真实转发服务
│   ├── mod.rs                # Proxy 对外接口导出
│   ├── config.rs             # ProxyConfig，仅组合子模块 Config
│   ├── service.rs            # Proxy facade 与 ForwardRouter 工厂装配
│   ├── forward/              # 请求转发与 SSE 会话维持
│   │   ├── mod.rs            # ForwardRouter trait, ForwardRouterFactory
│   │   ├── config.rs         # ForwardConfig
│   │   ├── router.rs         # 录制模式先等待 RecorderHook，再开始转发计时并维持 SSE
│   │   └── probe.rs          # 实现 replay::probe::ProbeClient（透明转发 + 计时，不录制）
│   ├── governance/           # 访问治理（限流/计费）
│   │   ├── mod.rs            # Governance trait, GovernanceFactory
│   │   ├── config.rs         # GovernanceConfig
│   │   ├── quota.rs          # 账户限流
│   │   └── billing.rs        # 计费统计
│   ├── account/              # 账号池管理
│   │   ├── mod.rs            # AccountManager trait, AccountManagerFactory
│   │   ├── config.rs         # AccountConfig
│   │   └── pool.rs           # 账号池缓存与健康状态
│   ├── provider/             # 无状态 Provider 协议适配
│   │   ├── mod.rs            # 按 ResolvedUpstream 创建 ProviderAdapter
│   │   ├── config.rs         # 启动配置中的兼容种子结构
│   │   ├── openai.rs         # OpenAI API 适配器
│   │   ├── anthropic.rs      # Anthropic API 适配器
│   │   └── sse.rs            # Provider SSE frame 解码
│   ├── trajectory/           # 轨迹观测
│   │   ├── mod.rs            # TrajectoryObserver trait, TrajectoryObserverFactory
│   │   ├── config.rs         # TrajectoryConfig
│   │   └── observer.rs       # 轨迹观测
│   └── telemetry/            # 转发打点
│       ├── mod.rs            # ProxyTelemetry trait
│       ├── config.rs         # ProxyTelemetryConfig
│       └── emitter.rs        # 打点发射（复用 common 传输）
├── recorder/                 # 录制与剧本生产服务
│   ├── mod.rs                # Recorder 对外接口导出
│   ├── config.rs             # RecorderConfig，仅组合子模块 Config
│   ├── hook/                 # 录制期 HookPlan 调度与执行编排
│   │   ├── mod.rs            # RecorderHook / HookPlanAdmin 接口与工厂导出
│   │   ├── config.rs         # RecorderHookConfig，嵌入 StoreConfig 与 HookExecutionConfig
│   │   ├── coordinator.rs    # 推进剧本 step；转发计时前取得并执行目标计划项
│   │   ├── schedule.rs       # Ready 时将 next_n_steps 固化为绝对 target_step
│   │   └── store/            # HookPlan 调度状态存储端口与实现
│   │       ├── mod.rs        # ScheduledHookStore 抽象与工厂导出
│   │       ├── config.rs     # ScheduledHookStoreConfig，仅封装存储实现配置
│   │       ├── interface.rs  # publish_plan / take_due 的原子存储契约
│   │       ├── factory.rs    # 创建并隐藏具体调度存储实现
│   │       └── file.rs       # 文件实现：按 screenplay_id 保存 target_step 有序计划
│   ├── session/              # 会话录制（逐 chunk 时间戳）
│   │   ├── mod.rs            # SessionRecorder trait, SessionRecorderFactory
│   │   ├── config.rs         # SessionConfig
│   │   └── recorder.rs       # 逐 chunk 时间戳录制
│   ├── builder/              # 剧本构建
│   │   ├── mod.rs            # ScriptBuilder trait, ScriptBuilderFactory
│   │   ├── config.rs         # BuilderConfig
│   │   └── builder.rs        # 轨迹 + 实际执行 HookOperation → 结构化剧本
│   ├── trim/                 # 工具集剪切与归一化
│   │   ├── mod.rs            # ToolTrim trait, ToolTrimFactory
│   │   ├── config.rs         # TrimConfig
│   │   └── trimmer.rs        # 工具集剪切与归一化
│   ├── format/               # 跨 Provider 剧本格式适配
│   │   ├── mod.rs            # ProviderFormatter trait, ProviderFormatterFactory
│   │   ├── config.rs         # FormatterConfig
│   │   ├── openai.rs         # OpenAI 剧本格式
│   │   ├── anthropic.rs      # Anthropic 剧本格式
│   │   └── custom.rs         # 自建集群剧本格式
│   ├── version/              # 版本/元数据/发布
│   │   ├── mod.rs            # VersionManager trait, VersionManagerFactory
│   │   ├── config.rs         # VersionConfig
│   │   └── manager.rs        # 版本/元数据/发布
│   └── telemetry/            # 录制打点
│       ├── mod.rs            # RecorderTelemetry trait
│       ├── config.rs         # RecorderTelemetryConfig
│       └── emitter.rs        # 打点发射（复用 common 传输）
├── replay/                   # 回放引擎
│   ├── mod.rs                # ReplayEngine 导出
│   ├── engine/               # 回放编排、启动选择策略查询与按需缓存刷新
│   │   ├── mod.rs            # 引擎接口导出
│   │   ├── instance.rs       # 装配、启动容量参数、索引缓存与 last_update 通知
│   │   ├── locked.rs         # 锁带会话和链内匹配
│   │   ├── dispatch.rs       # 匹配、Hook、整形与探针编排
│   │   └── stream.rs         # 响应帧、流构造与计数
│   ├── config.rs             # ReplayConfig，仅组合子模块 Config
│   ├── matcher/              # 请求匹配（节点语义 → key 等价类 → select 选择）
│   │   ├── mod.rs            # 声明与导出
│   │   ├── config.rs         # MatcherConfig（select）
│   │   ├── index.rs          # GlobalIndex：exact → 最长 prefix → structured，key → 跨剧本候选列表
│   │   ├── select.rs         # 候选选择策略（latest/first/weighted/seed）
│   │   └── trie.rs           # 前缀 Trie（节点 value 为候选列表）
│   ├── hook/                 # 回放期可选 HookOperation 执行门
│   │   ├── mod.rs            # ReplayHookGate 接口与工厂导出
│   │   ├── config.rs         # ReplayHookConfig，嵌入 HookExecutionConfig
│   │   └── gate.rs           # 匹配后执行可选 HookOperation；完成后才放行 shaping
│   ├── shaping/              # 延迟整形
│   │   ├── mod.rs            # 声明与导出（types/shaper/factory 等）
│   │   ├── config.rs         # ShaperConfig
│   │   ├── types.rs          # ChunkTiming / ShapeContext
│   │   ├── shaper.rs         # LatencyShaper trait + ResponsePlan（plan → execute 契约）
│   │   ├── factory.rs        # create_shaper 工厂
│   │   ├── direct.rs         # 直接指标整形
│   │   └── model/            # 模型化延迟计算
│   │       ├── mod.rs        # ModelBasedShaper
│   │       ├── config.rs     # ModelConfig
│   │       ├── queue.rs      # 阻塞/排队模型
│   │       ├── kv.rs         # KV 策略模型
│   │       ├── prefix.rs     # 前缀长度模型
│   │       └── pd.rs         # PD 分离模型
│   ├── probe/                # 探针同步回放（replay-proxy）
│   │   ├── mod.rs            # 探针模块导出（ProbeClient / ProbeConfig / ProbePlan / 门控）
│   │   ├── config.rs         # ProbeConfig：mode(sync/async)、sync_tail、裁剪、超时、回退
│   │   ├── client.rs         # ProbeClient trait（replay 定义端口）+ ProbeHandle
│   │   └── gate.rs           # sync 门控流 + 测量打点（replay.probe）
│   ├── fault/                # 扰动注入
│   │   ├── mod.rs            # FaultInjector trait, FaultInjectorFactory
│   │   ├── config.rs         # FaultConfig
│   │   ├── heavy_tail.rs     # 重尾延迟注入
│   │   ├── mid_stream.rs     # mid-stream 停顿注入
│   │   └── reset.rs          # 连接重置注入
│   ├── script/               # 剧本加载
│   │   ├── mod.rs            # 剧本加载模块声明与导出
│   │   ├── config.rs         # ScriptLoaderConfig
│   │   └── loader.rs         # last_update 标脏、按访问加载剧本缓存
│   ├── fallback/             # 剧本缺失回退转发（miss → 真实转发链路）
│   │   ├── mod.rs            # 声明与导出（FallbackConfig / 决策入口）
│   │   ├── config.rs         # FallbackOnMiss（error/forward）与 FallbackConfig
│   │   └── decision.rs       # miss 决策 + 转发委托 + replay.fallback 打点
│   └── telemetry/            # 回放打点
│       ├── mod.rs            # ReplayTelemetry trait
│       ├── config.rs         # ReplayTelemetryConfig
│       └── emitter.rs        # 打点发射（复用 common 传输）
├── script_store/             # 剧本仓库（版本化文件存储/元数据）
│   ├── mod.rs                # ScriptStore trait, ScriptStoreFactory 导出
│   ├── config.rs             # ScriptStoreConfig
│   ├── edit.rs               # 条件编辑快照、录制节点 merge 与健康状态辅助
│   ├── health.rs             # 最新磁盘版本严格健康检查
│   ├── file_store.rs         # 文件系统实现（版本化目录，per-id 原子录制 merge + 条件编辑 + 持久 revision）
│   ├── grouped.rs            # 多根仓库（全局 master + 各组目录，组创建复制、录制同步回全局）
│   └── meta.rs               # 元数据与版本索引
├── control/                  # 运行/剧本/账号/状态四个管理面
│   ├── mod.rs                # 导出 RuntimeControl/ScriptControl/AccountControl 接口
│   ├── group/                # 服务组管理面
│   │   ├── mod.rs            # GroupControl 对外接口导出
│   │   ├── config.rs         # GroupControlConfig，仅组合子模块 Config
│   │   └── manager.rs        # 组 CRUD、组级策略、候选剧本管理
│   ├── runtime/              # 运行控制面
│   │   ├── mod.rs            # RuntimeControl 对外接口导出
│   │   ├── config.rs         # RuntimeControlConfig，仅组合子模块 Config
│   │   ├── api/              # 配置 API
│   │   │   ├── mod.rs        # ConfigApi trait, ConfigApiFactory
│   │   │   ├── config.rs     # ApiConfig
│   │   │   └── api.rs        # 配置 API（接收实验参数）
│   │   ├── policy/           # 策略管理（校验/版本化/合并）
│   │   │   ├── mod.rs        # PolicyManager trait, PolicyManagerFactory
│   │   │   ├── config.rs     # PolicyConfig
│   │   │   └── manager.rs    # 校验/版本化/合并策略
│   │   ├── store/            # 策略存储
│   │   │   ├── mod.rs        # PolicyStore trait, PolicyStoreFactory
│   │   │   ├── config.rs     # PolicyStoreConfig
│   │   │   └── file_store.rs # 策略文件存储
│   │   └── dispatch/         # 策略下发
│   │       ├── mod.rs        # Dispatcher trait, DispatcherFactory
│   │       ├── config.rs     # DispatchConfig
│   │       └── dispatcher.rs # 向数据面推送策略变更
│   ├── script/               # 剧本管理面
│   │   ├── mod.rs            # ScriptControl 对外接口导出
│   │   ├── config.rs         # ScriptControlConfig，仅组合子模块 Config
│   │   ├── api/              # 剧本管理 API
│   │   │   ├── mod.rs        # MgmtApi trait, MgmtApiFactory
│   │   │   ├── config.rs     # ApiConfig
│   │   │   └── api.rs        # 剧本管理 API（查看/编辑/导入导出）
│   │   ├── job/              # 录制任务编排
│   │   │   ├── mod.rs        # RecordJob trait, RecordJobFactory
│   │   │   ├── config.rs     # JobConfig
│   │   │   └── job.rs        # 录制任务编排（启停/跟踪）
│   │   ├── hook_plan/        # 剧本级 HookPlan 编辑与发布
│   │   │   ├── mod.rs        # HookPlanControl 接口与工厂导出
│   │   │   ├── config.rs     # HookPlanControlConfig
│   │   │   └── manager.rs    # 校验完整序列并在 Ready 时发布到 RecorderHook
│   │   ├── version/          # 剧本版本管理
│   │   │   ├── mod.rs        # VersionManager trait, VersionManagerFactory
│   │   │   ├── config.rs     # VersionConfig
│   │   │   └── manager.rs    # 剧本版本/元数据/发布
│   │   ├── validate.rs       # 剧本严格格式一致性校验（编辑后保证可加载）
│   │   └── store/            # 仓库访问
│   │       ├── mod.rs        # StoreAccess trait, StoreAccessFactory
│   │       ├── config.rs     # StoreAccessConfig
│   │       └── access.rs     # 剧本仓库读写（依赖 script_store::ScriptStore）
│   ├── account/              # 账号管理面
│       ├── mod.rs            # AccountControl 对外接口导出
│       ├── config.rs         # AccountControlConfig，仅组合子模块 Config
│       ├── api/              # 账号管理 API
│       │   ├── mod.rs        # AccountApi trait, AccountApiFactory
│       │   ├── config.rs     # ApiConfig
│       │   └── api.rs        # 账号管理 API
│       ├── vault/            # 凭据保管库
│       │   ├── mod.rs        # CredentialVault trait, CredentialVaultFactory
│       │   ├── config.rs     # VaultConfig
│       │   └── vault.rs      # 凭据加密存储
│       ├── quota/            # 配额与限流策略
│       │   ├── mod.rs        # QuotaManager trait, QuotaManagerFactory
│       │   ├── config.rs     # QuotaConfig
│       │   └── manager.rs    # 配额/限流/计费策略
│       ├── health/           # 账号健康检查
│       │   ├── mod.rs        # HealthChecker trait, HealthCheckerFactory
│       │   ├── config.rs     # HealthConfig
│       │   └── checker.rs    # 账号健康检查
│       ├── dispatch/         # 账号池下发
│       │   ├── mod.rs        # Dispatcher trait, DispatcherFactory
│       │   ├── config.rs     # DispatchConfig
│       │   └── dispatcher.rs # 账号池与治理策略下发
│   └── state/                # 运行时状态持久化（ControlState，见 07-runtime-state-persistence）
│       ├── mod.rs            # ControlState / StateStore 导出
│       ├── config.rs         # ControlStateConfig（state_file 路径，仅组合子模块 Config）
│       ├── data.rs           # ControlState 结构、Default、从 AppConfig 提取种子
│       └── store.rs          # StateStore：load / save（原子写 tmp + rename）
└── telemetry/                # 全量打点导出器
    ├── mod.rs                # Ingestor 入口导出
    ├── config.rs             # TelemetryConfig，仅组合子模块 Config
    ├── ingest/               # 打点接收
    │   ├── mod.rs            # Ingestor trait, IngestorFactory
    │   ├── config.rs         # IngestConfig
    │   └── ingestor.rs       # 接收各模块打点
    ├── clock/                # 时钟对齐
    │   ├── mod.rs            # ClockNormalizer trait, ClockNormalizerFactory
    │   ├── config.rs         # ClockConfig
    │   └── align.rs          # 多实例时钟对齐
    ├── correlate/            # 会话关联
    │   ├── mod.rs            # Correlator trait, CorrelatorFactory
    │   ├── config.rs         # CorrelateConfig
    │   └── correlator.rs     # 会话/请求/chunk 关联
    ├── buffer/               # 缓冲队列（削峰容错）
    │   ├── mod.rs            # Buffer trait, BufferFactory
    │   ├── config.rs         # BufferConfig
    │   └── queue.rs          # 本地持久化缓冲（削峰容错）
    └── export/               # 标准格式导出
        ├── mod.rs            # Exporter trait, ExporterFactory
        ├── config.rs         # ExportConfig
        └── exporter.rs       # 标准格式导出

web/
├── src/
│   └── main.rs               # 独立 Web 进程：自动发现核心服务、托管静态资源并代理 /api
└── ui/
    └── src/
        ├── App.jsx           # 顶层 Tab 导航
        ├── api.js            # 同源 /api 调用封装
        ├── components/       # Schema 表单、Agent 指令与 HookPlan 编辑器
        └── pages/
            ├── Overview.jsx  # 服务组与策略总览
            ├── Scripts.jsx   # 剧本详情和 Hook 序列管理
            ├── Upstreams.jsx # Upstream 注册、凭据更新、默认选择与真实连接测试
            ├── Governance.jsx # 治理与计费
            └── Telemetry.jsx # 遥测与校准
```

## 模块间依赖（接口级）

- `bootstrap` → `upstream` / `proxy` / `replay` / `gateway`（组合根装配，不承载业务规则）
- `gateway` → `control/account` → `upstream::UpstreamService`（上游管理 API），`gateway` → `proxy` / `replay`（模式路由），`gateway` → `telemetry`（打点）
- `gateway`（GroupRouter）→ `script_store`（按组候选剧本范围匹配）
- `proxy` → `upstream::UpstreamService`（按请求模型解析已验证连接），`proxy` → `recorder`（录制模式输出轨迹），`proxy` → `telemetry`
- `recorder` / `script_control` → `script_store`（写剧本；组录制同步回全局），`replay` → `script_store`（读剧本）
- `control/runtime` → `gateway` / `proxy` / `replay`（下发策略）
- `control/group` → `gateway`（下发组策略与候选集）
- `control/account` → `proxy`（下发账号池与治理策略）
- `upstream` → Provider 模型目录（注册/修改/测试时真实探测）；凭据与 catalog 由自身 storage 私有持久化
- `control/state` → `control/group` / `control/runtime` / `gateway/router` / `proxy/governance`（复用配置契约类型，持久化运行期配置快照）
- `proxy` → `replay`（实现 `ProbeClient` 探针端口；运行时调用方向为 replay → proxy，依赖倒置）
- `replay` → `proxy`（剧本缺失回退端口：复用 `gateway::router::LlmBackend`，组合根注入 `ForwardBackend`；依赖倒置，replay 不感知 proxy 实现）
- 各模块 → `common/telemetry`（复用打点传输）→ `telemetry`（汇聚导出）

组是配置 / 剧本隔离单元。端点形态为 `/mode/<mode>/<protocol-suffix>`（默认组）与 `/groups/<group>/<mode>/<protocol-suffix>`（服务组），协议后缀由协议层决定。

### Upstream 连接准入

静态 Provider 配置是 Upstream catalog 不存在时的启动候选。注册顺序为：解析凭据引用 → 请求真实模型目录 → 校验默认模型 → 注册连接。验证失败的候选不进入可用连接集合。

Web 和 `/internal/upstreams*` API 通过 `UpstreamService` 管理连接、模型目录和凭据。Proxy 只消费 `ResolvedUpstream`，凭据解析和存储由 Upstream 模块负责。

### 构造与配置

跨模块调用通过公开契约进行，具体实现由组合根装配。同一抽象使用统一的构造入口，调用方只持有需要的接口。

每个模块在自己的 `config.rs` 中定义配置。上层配置嵌入子模块配置并整体传递，公共逻辑放入 `common/` 或 `shared/`。

## 前端（独立二进制，可选部署）

- 前端位于 `web/` 独立 crate，构建产物独立（`agent-cassette-web`），**不进入 `src/` 核心树**，核心进程不依赖前端；
- 前端只通过网关控制面 API（`/internal/*`）与后端交互（接口契约见 docs/manual/api.zh.md），部署时前后端可分离（同机或异机）；
- 剧本管理支持查看/编辑：web 提供 JSON 视图与编辑框，服务端做严格格式一致性校验（缺失/损毁状态禁止修改）；
- 技术形态：Rust BFF 托管 React/Vite 构建产物，`/api` 同源代理到控制面；
- 边界：前端不含数据面逻辑（录制/回放/匹配/整形均在核心进程），也不直连剧本仓库或遥测文件，一律经控制面 API。

## 配置生成（内建于 agent-cassette）

- `agent-cassette gen-config [--overwrite-comments] [配置路径] [Markdown 路径]` 使用 toml-config-fill 按配置结构体的字段文档生成 TOML。已有文件默认通过 `load_and_save` 补齐缺失配置，保留已有值和注释。`--overwrite-comments` 使用 `update` 重新生成字段注释。配置字段的英文文档注释说明用途、可选值及其含义，并按需说明单位、空值语义和生效条件。无配置字段的模块表标注 `Reserved for future configuration.`。
- `agent-cassette schema` 和 Markdown 配置参考使用 JsonSchema。服务启动时读取并校验配置，缺少文件时提示生成命令。

## 性能测试

```text
benchmark/
├── run                       # 性能测试入口
├── framework/                # 命令行、进程管理和执行调度
│   ├── scenario/             # 场景接口、数据类、自动注册和实例工厂
│   ├── measurement/          # 进程采样与测量数据
│   └── report/               # 结果组合、带字段注释的 JSONC 报告与 Markdown 展示
├── scenarios/                # 按功能域、操作和后端组织的场景
│   └── workload/replay/aenv-sandbox/
│       ├── config.toml       # 数据集选择、负载和测量参数
│       ├── groups/           # Agent Cassette 配置组
│       ├── scenario.py       # 场景编排
│       ├── contracts.py      # Workload 执行结果、指标和报告类型
│       ├── client.py         # Workload REST 客户端
│       └── metrics.py        # 命令、轨迹与批次指标
├── support/
│   ├── service.py            # Rust 测试服务的构建和进程管理
│   └── aenv-simulator/src/   # 独立的 AgentENV 协议模拟服务
│       ├── main.rs           # Tokio 运行时和进程入口
│       ├── config.rs         # 模拟服务配置
│       ├── server.rs         # HTTP 连接与请求路由
│       ├── sandbox.rs        # 模板和共享沙箱状态
│       └── process.rs        # Connect 进程事件编码
├── dataset/tiny/workload/    # 轨迹清单与输入文件
└── reports/                  # 本地性能报告
```

[性能测试](../../benchmark/README.md)通过正式启动入口和 REST API 驱动 Agent Cassette。模拟服务仅用于性能测量，端到端回归使用真实 AgentENV。

## 测试约定

不写模块层级以下的单元测试；测试最小单元是 container 功能。端到端回归测试统一放 `tests/`：入口 `tests/e2e.rs`，用例按主题拆分至 `tests/cases/<case_name>.rs`，共享工具放 `tests/common/`；按 container 走真实使用流程（真实进程、真实端口），禁止任何 Mock。

涉及 Provider 的验证使用调用者明确提供的真实连接，模型 ID 来自该连接实际返回的模型目录。不得根据密钥推断供应商或模型。构建、格式化和提交规范见 [AGENTS.md](../../AGENTS.md)。

<!-- 录制与缓存契约 -->

录制器只提交本次请求的节点，各仓库在自己的写事务中合并。服务组接收本次节点，不接收全局合并后的全量快照。提交成功后仅通知对应回放缓存刷新 last_update。回放缓存按访问时的更新时间与仓库修订号判断是否过期，由回放侧从仓库加载并构建索引。通知不读盘、不传剧本快照、不启动后台刷新。加载使用开始时的更新时间，加载期间的更新会让这次缓存保持过期，供下一次访问刷新。
