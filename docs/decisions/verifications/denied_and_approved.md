# 限制与校验决策

<!-- 本文记录限制的来源、适用条件、用户决定和处理范围。审查不授权修改运行时代码。位置中的行号用于定位当前审查对象。 -->

业务上限、超时、缓存容量、重试和分类阈值必须来自所属模块的外部配置。把数字提取为常量、补注释或写入文档，不能替代外部配置。无必要的限制应删除，不默认增加配置。配置只能承载确实需要的策略。

`[x]` 表示用户拒绝该类硬编码策略。`[?]` 表示现有行为需要确认依据。建议保留不等于用户批准。协议编码、单位换算、数学定义和明确测试场景的输入不作为业务限制处理。

## 范围与判断方式

扫描范围包含 `src/`、`web/`、`scripts/`、`tests/`、容器构建与启动文件，并对照架构、模块契约和使用手册。审查涉及 395 个 Rust、JavaScript、JSX、CSS、Python 和 Shell 文件。第三方依赖、生成资源和数据样本不作为项目实现审查。

候选项按容量、超时、深度、截断、过滤、白名单、拒绝分支和静默回退检索，再检查配置来源和调用路径。下表按同一规则合并多处实现。它是静态审查结果，不代表通过运行验证了全部分支。

## 硬编码策略值

| 编号 / 决定 | 位置 | 规则与影响 | 建议处理范围 |
|---|---|---|---|
| N01 [x] | `web/ui/src/schema.js:39` | Schema 归一化最多 16 轮，正常的深层结构也会停止展开。 | 删除任意深度上限，按引用关系处理终止和循环。 |
| N02 [x] | `src/tool/driver/run.rs:71` | 工具主动执行的实例数最多 1024。请求中已经有 `instances`，实现额外封顶。 | 删除任意上限，保留执行所需的有效实例语义。 |
| N03 [x] | `src/tool/driver/schedule.rs:36` | 默认并发被截到 1024，显式并发也不得超过 1024。 | 删除额外封顶，使用请求的并发配置。避免进程流死锁所需的实际宽度另行保留。 |
| N04 [x] | `src/replay/engine.rs:395` | 每个锁带会话最多 16 条链位置，超出直接删除最早一条，会丢失回放进度。 | 删除任意链数上限。不能用缓存淘汰策略删除仍有业务意义的游标。 |
| N05 [x] | `src/replay/engine.rs:283` | 超过 10000 个会话时删除 600 秒未访问的游标，后续请求会重新创建会话。 | 会话回收策略交给所属模块配置，明确释放与到期语义。 |
| N06 [x] | `src/gateway/routes.rs:162`、`src/tool/service/routes.rs:53` | 两处把请求体上限写死为 64 MiB。 | 请求大小策略由相应模块配置，不能靠路由中的常量决定。 |
| N07 [x] | `web/src/main.rs:251` | BFF 请求体写死为 16 MiB，读取失败还会变成空请求体继续发给核心。 | 移除隐藏上限或使用外部配置，取消错误转为空请求体的行为。 |
| N08 [x] | `src/telemetry/buffer/queue.rs:7,56` | 最近事件固定只留 1024 条，调用者传入更大的 limit 仍被截断。 | 历史窗口容量由 telemetry 配置，查询不能暗中改写请求值。 |
| N09 [x] | `src/telemetry/ingest/ingestor.rs:30,40` | 通道容量是配置值乘 4 且至少 1024，刷盘阈值最多 256。 | 明确配置各容量，或直接采用已有容量配置，删除隐藏倍率与夹限。 |
| N10 [x] | `src/proxy/forward/router.rs:109` | 转发通道容量固定为 1024，影响背压时机。 | 保留背压能力，容量由 forward 模块配置。 |
| N11 [x] | `src/replay/script/loader.rs:9` | 回放剧本缓存固定为 4096，超出随机逐出条目。 | 缓存策略由 script 模块配置。逐出可重载的数据与丢游标不同。 |
| N12 [x] | `src/script_store/file_store.rs:40` | 活跃剧本缓存固定为 16。 | 容量由 script_store 配置，不限制实际可存储剧本数量。 |
| N13 [x] | `src/recorder/session/recorder.rs` | 录制层不维护会话锁表，仓库事务保护节点合并。 | 通知只更新回放缓存的 `last_update`，由回放访问方按需加载；服务组只合并本次录制节点。 |
| N14 [x] | `src/script_store/file_store.rs:41,68` | 写锁清理周期固定为每 8192 次调用。这里只清理已无持有者的 Weak 条目。 | 清理周期属于存储模块策略，应由配置承载。 |
| N15 [x] | `src/upstream/probe.rs:16` | 模型目录请求固定 15 秒超时。 | 超时由 upstream 配置。 |
| N16 [x] | `src/upstream/probe.rs:98` | 上游错误正文只返回前 512 个字符，后文无法从该响应取回。 | 默认完整保留诊断信息，确需摘要时提供配置及完整内容入口。 |
| N17 [x] | `src/mcp/shim.rs:91` | shim 到网关的回放 HTTP 请求固定 120 秒超时。录制时延的 sleep 在响应后执行，不受此超时覆盖。 | 网关调用超时由 MCP 配置。不能把它误称为录制时延上限。 |
| N18 [x] | `src/mcp/shim.rs:13,156,165` | 帧上报固定重试 3 次、间隔 50ms，然后丢弃帧。 | 重试与失败处置由 MCP 配置，明确录制不完整状态。 |
| N19 [x] | `src/common/daemon/runner.rs:22,287` | 后台启动 15 秒、停止 10 秒、轮询 100ms、连接探测 300ms，均固定。 | 生命周期等待参数由 daemon 配置或命令行输入。 |
| N20 [x] | `src/replay/shaping/model/prefix.rs:11` | 用户配置的吞吐率低于 0.001 时被静默抬高。 | 不改写正的有效配置。零值如何表达应服从配置语义。 |
| N21 [x] | `src/recorder/actrail/client.rs:17` | 外部 timeout_ms 被额外强制至少 1ms。 | 按外部超时配置执行，明确零值语义。 |
| N22 [x] | `src/replay/fault/mid_stream.rs:21` | 流中停顿固定增加 1000ms，只能配置位置，不能配置时长。 | 时长纳入 fault 子模块配置。 |
| N23 [x] | `src/replay/shaping/model/queue.rs:17` | 每个超额并发固定增加基准延迟的 1/10。 | 排队斜率应来自模型配置，不能当作数学常量。 |
| N24 [x] | `src/replay/shaping/model/pd.rs:17,25` | PD 分离固定让 TTFT 乘 1.5、TPOT 乘 0.5。外部只有开关。 | 倍率来自 PD 配置或明确模型参数。 |
| N25 [x] | `src/profile/classify.rs:28` | 根进程判断使用 95% 覆盖率、10ms 起点容差和包络时长的 1/200。会改变工具统计。 | 优先使用明确进程身份。需要启发式时，阈值由画像模块配置。 |
| N26 [x] | `src/replay/matcher/index.rs:158,164` | structured 匹配中 model 加 100、role 加 10、prefix 加字节长度，混合分数决定选择。 | 权重必须来自 matcher 配置，或改为明确的排序规则。 |
| N27 [x] | `src/common/contracts/request/normalized.rs:63` | 日期候选文本只有长度 5..30 才被替换，长度决定请求签名是否变化。 | 删除猜测式长度门槛，日期处理使用明确的输入语义。 |
| N28 [x] | `src/common/helpers/validate.rs:7` | 所有 id 固定限制在 128 字节以内。 | 删除任意长度上限，确需限制时由存储/入口配置承载。路径合法性另行处理。 |
| N29 [x] | `src/gateway/control/api.rs:494` | 校准固定 50 个样本、间隔 1ms。虽然有内部 CalibrationConfig，API 调用者不能设置。 | 将校准参数接入外部配置或请求。内部结构体不等于外部配置。 |
| N30 [x] | `src/proxy/forward/router.rs:154` | 计费用响应字符数除以 4 估算 token，忽略已经收集的 Provider usage。 | 优先使用真实 usage。估算模式及换算率需要明确配置。 |
| N31 [x] | `web/ui/src/components/script_mapping/MatchEntryRail.jsx:4,45` | 条目预览固定截到 86 字符，辅助标签固定 48 字符。详情保留原值，但列表本身不可读全。 | 使用不删文本的布局呈现，或由可调展示参数控制摘要。 |
| N32 [x] | `web/ui/src/pages/Telemetry.jsx:56,108` | UI 只提供 50/100/200/500/1024 五个窗口选项。 | 从后端能力/配置获取范围，允许用户指定查询量。 |
| N33 [x] | `docker-entrypoint.sh:22` | 就绪探测固定 50 次、每次 0.2 秒，地址固定 8080。 | 使用实际监听配置与可配置的启动等待策略。 |
| N34 [x] | `scripts/e2b/e2b_record.py:26,41,91,100,122,144`、`scripts/e2b/e2b_replay.py:22,53,69,137,146,165` | 操作脚本的网络超时 3/5/30 秒、进程/沙箱超时 1800 秒、采集启动等待 2 秒固定。 | 暴露脚本参数或配置，保留合理默认值。 |
| N35 [x] | `scripts/e2b/e2e_test.py:28,46,67,132,185`、`scripts/e2b/tool_trace_test.py:18,34,88`、`scripts/overhead_bench.py:152,172,222,236`、`scripts/resource_bench.py:201,254,286` | 测试/基准工具的环境等待与网络超时硬编码。它们可能中断真实慢环境的验证。 | 环境等待参数可配置。固定测试场景的样本量和断言输入另行保留。 |
| N36 [x] | `scripts/e2b/e2b_replay.py:216` | 导出的对比摘要把 patch 截到 100 字符。 | 完整 patch 与摘要分开，不能让摘要替代完整结果。 |

## 非数字过滤与隐式策略

| 编号 / 决定 | 位置 | 行为、依据与影响 | 建议处理范围 |
|---|---|---|---|
| F01 [?] | `web/ui/src/schema.js:26,60` | anyOf/oneOf 默认只取第一个非 null 分支。只有 Option 的单一有效分支才支持这种处理。 | 多个有效分支应保留选择，不能静默丢分支。pickBranch 当前未见调用，effective 是实际入口。 |
| F02 [?] | `web/ui/src/components/SchemaForm.jsx:14` | 字符串数组按逗号拆分、trim 并删除空项，不能表达含逗号或首尾空白的值。 | 通用数组编辑器保持元素内容，不能把特定字段规则推广到所有数组。 |
| F03 [?] | `web/ui/src/components/SchemaForm.jsx:32` | JSON 文本输入每次必须已经合法才更新受控 value，正常编辑过程的中间状态被丢弃。 | 编辑草稿与提交值分离，不限制逐字符编辑过程。 |
| F04 [?] | `web/ui/help/site.js:54` | 目录仍无条件跳过所有 h1，包括文档中后续一级章节。 | 只排除明确作为页面标题的那个标题，或完整显示标题树。 |
| F05 [?] | `web/ui/help/site.js:20,81`、`web/ui/help/plugin.js:25` | 只收集首页链接可达资源，原生 HTML 链接只识别双引号，开发 MIME 类型只列 html/css/svg/png。 | 避免目录中未链接文档漏打包、单引号/srcset 资源漏转换、JPEG/WebP 等预览类型错误。 |
| F06 [?] | `src/common/contracts/protocol/request.rs:9`、`src/gateway/routes.rs:587` | message.content 被限定为字符串，数组内容在进入转发前就被拒绝。 | 透明转发不应被内部匹配模型限制。保留结构化内容并明确匹配语义。 |
| F07 [?] | `src/gateway/protocol/anthropic.rs:68,136,173,210` | 输入只映射部分顶层字段和 text/tool_use/tool_result 内容，其他块被忽略，工具结果只保留文本。 | 按协议适配保留内容，不能静默删语义。UC-11 要求跨 Provider 转换不丢语义。 |
| F08 [?] | `src/gateway/protocol/anthropic.rs:245` | tool_choice 字符串走固定名单，对象必须同时含 type 和 name，否则拒绝。 | 核对对象型选择策略的完整表示，不能以实现分支代替协议范围。 |
| F09 [?] | `src/proxy/provider/anthropic.rs:72,109,179` | 反向转换没有携带 tool_choice/top_p 等输入，只接受 function 工具，assistant 非文本块被忽略，非法工具参数变成空对象。 | 完整映射有对应语义的字段，取消静默删除与参数替换。 |
| F10 [?] | `src/proxy/provider/openai.rs:35`、`src/gateway/routes.rs:371` | OpenAI 请求强制 stream=true，入口最终始终返回 SSE，不遵从客户端 stream=false。Anthropic 入口单独处理了非流式。 | 对外响应形态遵循请求，内部流式实现不应限制客户端。 |
| F11 [?] | `src/proxy/forward/router.rs:203` | 结构化录制只提取 choices.first()。raw JSON 仍保留全部 choices，不能说原始响应全部丢失。 | 多 choice 的结构化录制与统计不能默认忽略其他候选。 |
| F12 [?] | `src/tool/protocol/wire.rs:10` | 工具请求和响应共用固定头白名单，只额外保留 x-metadata-*。自定义头、响应 Location 等会丢失。 | 依据协议与凭据处理要求过滤必要项，不默认白名单之外全丢。 |
| F13 [?] | `src/tool/protocol/wire.rs:38` | query 中只要出现 signature/token/access_token/api_key 就拒绝，且该转换同时用于 forward。 | 凭据不落盘有依据，但不应把字段名检测变成所有模式的功能禁令。 |
| F14 [?] | `src/tool/protocol/client.rs:25` | 沙箱 URL 必须是根路径，禁止反向代理的路径前缀。 | 核对 envd 部署契约，支持路径前缀时应按 URL 正确拼接。 |
| F15 [?] | `src/tool/service/session.rs:92` | 录制/转发永远选第一个目标，多目标仅主动执行时轮转。文档描述该行为但未提供会话选择。 | 需要会话选择目标能力，不能把列表配置简化为固定首项。 |
| F16 [?] | `src/tool/protocol/resource/bindings.rs:58,139` | 主动重放遇到压缩的资源帧拒绝处理，输入侧甚至将所有非零 flag 视作压缩。 | 区分帧语义与不支持的编码，按实际协议补足解码。不是加数字配置即可修复。 |
| F17 [?] | `src/mcp/http/handlers.rs:64,298` | MCP HTTP 忽略客户端请求头，只设置少量固定头，丢失认证、协议版本及恢复游标等上下文。 | 透明转发保留必要端到端上下文，凭据策略单独处理。 |
| F18 [?] | `src/mcp/http/handlers.rs:294,337` | GET 流录制仅转发，回放直接 405，无法回放服务端主动消息。 | 属于功能范围缺口，应核对 MCP 录制契约并补足，不能当作无关数据。 |
| F19 [?] | `src/mcp/service.rs:74,308` | 非 tools/call 的匹配键只包含 method，不包含 params。 | 资源 URI 等不同参数可能命中同一桶，匹配依据需要保留请求语义。 |
| F20 [?] | `src/mcp/service.rs:331`、`src/vcr/service.rs:398` | 录制条目耗尽后永远复用末条。 | 耗尽行为由显式策略决定，不能无条件制造额外成功响应。 |
| F21 [?] | `src/profile/classify.rs:40` | 只要执行片段完全位于 LLM 请求期间就认定为框架行为并从工具统计剔除。 | 并行 Agent 不满足“等待模型时不执行工具”的假设。应使用实际身份/因果信息。 |
| F22 [?] | `src/common/contracts/request/normalized.rs:31,54` | 对所有消息拼接结果按四种英文前缀替换日期，不限 system role。 | 工具输出或用户正文也可能被改写。归一化范围需要显式依据，避免匹配碰撞。 |
| F23 [?] | `src/common/helpers/validate.rs:10` | 所有 id 只允许 ASCII 字母数字及点、横线、下划线，阻止中文等名称。此规则也没有排除单独的 . 或 ..。 | 路径安全按路径成分处理，不能用业务字符白名单替代。 |
| F24 [?] | `src/upstream/service.rs:209`、`src/upstream/probe.rs:39` | 注册/修改必须能读取模型目录且默认模型出现在返回结果中。探测只取一次 data，没有分页。 | 真实目录校验是现有明确契约，但不能把第一页当完整目录。仅支持推理的上游属于需确认的契约范围。 |
| F25 [?] | `src/upstream/service.rs:183` | 模型找不到或不唯一时静默改用默认模型，包括显式 upstream/model 未解析成功的情况。 | 用户显式模型意图不应被静默替换，回退需要明确策略。 |
| F26 [?] | `src/proxy/provider/config.rs:22`、`src/upstream/service.rs:38` | 全配置要求 provider 字段，首次没有 catalog 时必须真实注册上游，即使只做离线 replay。 | 初次离线回放应能只依赖本地录制资产，配置与注册按使用能力装配。 |
| F27 [?] | `src/common/service_discovery/registry.rs:59,74` | 发现记录仅接受 format_version=1，且 Web 必须发现唯一核心，无目标选择。 | 版本限制需具体格式语义依据。多核心不能随机选择，但应有显式选择入口。 |
| F28 [?] | `src/common/hook_execution/cli/operation.rs:16` | hook 仅接受 version=1。 | 确认版本对应的 payload 语义，不把版本数字本身当充分拒绝依据。 |
| F29 [?] | `src/common/hook_execution/factory.rs:31`、`src/common/hook_execution/cli/executor.rs:38,65` | 一次 execute 重复 validate，并多次反序列化同一个 operation，固定配置的 timeout 非零也反复校验。 | 在受控调用链集中一次解析/校验，保留用户配置的开关与允许列表。 |
| F30 [?] | `src/recorder/hook/store/file.rs:35`、`src/recorder/hook/store/config.rs:28` | 启动配置与工厂打开重复检查同一个路径非空。 | 核对直接构造入口后，集中在拥有输入的一层。 |
| F31 [?] | `src/script_store/file_store.rs:416,439`、`src/control/script/validate.rs:6` | 编辑路径重复检查 id，写入后全量重读并再次检查节点数。 | 区分外部输入校验、锁内并发检查与自己刚写出的重复证明。revision 比较必须保留，重读成本需重新论证。 |
| F32 [?] | `src/script_store/file_store.rs:145`、`src/vcr/store.rs:80` | 部分读取路径跳过损坏行继续提供残缺录制，另一些路径严格失败。 | 不完整资产处理策略应明确且一致，不应只靠日志告警。 |
| F33 [?] | `src/replay/calibrate.rs:51` | 漂移比较只取两组数据的较短长度，遗漏的 chunk 不反映在漂移值中。 | 完整性与时序误差分别报告，不能靠截短掩盖缺失。当前未见生产调用该辅助函数。 |
| F34 [?] | `web/src/main.rs:263` | BFF 响应只转发 Content-Type 和 ETag，其他端到端响应头丢失。 | 核对 Content-Disposition、Location 等控制面接口需要的响应头，不能以固定两项代替完整契约。 |

## 有外部输入或明确语义的边界

| 类别 | 位置 | 判断 |
|---|---|---|
| 外部配置的限制 | `src/vcr/config.rs`、`src/proxy/governance/config.rs`、`src/replay/probe/config.rs`、`src/common/hook_execution/cli/config.rs`、`src/recorder/trim/config.rs` | VCR 大小与超时、治理限流、探针 token/超时/并发、Hook 超时/允许列表、工具剪切列表都有外部配置，不属于隐藏魔数。 |
| 外部配置的默认值 | `src/replay/shaping/config.rs`、`src/replay/shaping/model/config.rs`、`src/control/runtime/policy.rs` | 50ms、20ms、queue=100 等若作为真正可覆盖的配置默认值，不是硬上限。不得再在执行层覆盖用户值。 |
| 请求可覆盖的默认值 | `src/proxy/provider/anthropic.rs:90` | 缺少 max_tokens 时使用 2048，但请求提供时直接采用请求值。这是隐藏默认值，不是 2048 封顶。建议默认值归 provider 配置。 |
| 配置夹限 | `src/replay/shaping/model/kv.rs:11` | 概率范围 0..1 有数学依据，但静默改写外部配置仍需明确语义。不能把边界合法性与任意业务上限混为一谈。 |
| 死锁约束 | `src/tool/driver/schedule.rs:37` | cap 不小于实际进程流宽度有具体调用依据。长驻 Start/Connect 流会等待后续 SendInput/CloseStdin。与 1024 封顶分开处理。 |
| 并发写保护 | `src/script_store/file_store.rs:427` | 锁内 revision 比较防止编辑覆盖并发录制，是 UC-19 的明确要求。不能作为重复校验删除。 |
| 状态与协议约束 | `src/tool/trace/store.rs:57`、`src/tool/record/session.rs:60`、`src/tool/protocol/resource/protobuf.rs` | 未完成调用不能封存为完整 trace，损坏字节不能按有效 protobuf 解析，均有直接数据语义。 |
| 路由选择 | `src/gateway/router/config.rs`、`src/script_store/grouped.rs`、`web/src/main.rs:225` | 启用模式和候选集来自外部配置。BFF 仅代理控制面是当前模块契约，不是隐藏数量限制。 |
| 仅 UI 呈现 | `web/ui/src/components/primitives/CodeBlock.jsx`、`web/ui/src/pages/Profile.jsx:38`、`web/ui/src/components/AgentRunGuide.jsx:72` | 代码框高度、0.15% 最小绘图宽度、复制提示 1500ms 不删除业务数据，也不拒绝请求。应由组件参数/主题集中管理，不列为数据截断。 |
| 协议与数学常量 | `src/tool/protocol/connect.rs`、`src/replay/rng.rs`、`src/profile/quantiles.rs` | Connect 帧头长度、随机算法位移和系数、分位数定义、毫秒换算、HTTP 状态值不应任意配置化。 |
| 测试场景数据 | `tests/`、`web/tests/`、基准脚本 | 样本数量、预期时间和测试输入不是生产能力上限。环境等待阈值见 N35，不据此删除测试断言。 |
| 未生效的默认模型构造 | `src/replay/engine.rs:987` | cfg_model_from_policy 内重复写死模型默认值，但 model 模式且 policy.model 缺省时实际使用已有 model_shaper。属于冗余构造，不应误报为覆盖外部模型配置。 |

## 构建范围问题

| 位置 | 问题与影响 | 建议 |
|---|---|---|
| `Dockerfile:10`、`.dockerignore:3` | UI 构建只复制 web/ui，而帮助生成器依赖项目 docs。构建上下文还排除了 docs/assets/Markdown，容器中不能生成帮助。 | 构建应包含真实文档与引用资源，保持生成器相对目录结构。 |
| `Dockerfile:37`、`web/build.rs` | Rust 阶段只复制 web/src，没有复制 build.rs，也没有其前端依赖与源码。新 Cargo 构建链路在容器构建中没有接入。 | 统一容器与本地的构建输入，不声称单独验证本地 Cargo 就覆盖了容器发布。 |

上述条目只记录审查判断。修改范围尚未执行。新增配置必须放在所属子模块的 config.rs，上层嵌套传递，不扁平化，也不逐字段复制默认值。
