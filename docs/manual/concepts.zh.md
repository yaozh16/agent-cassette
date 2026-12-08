# 核心概念

## 一句话心智模型

Agent Cassette 是一个**可控的假 LLM 端点**：把它配置成 Agent 的 `base_url`，Agent 的所有请求都先经过这里。你可以让它转发到真实后端并录下来，也可以完全不联网、按录制内容确定性回放，还能对响应节奏和故障行为做精确编程。LLM 从"不可控的外部依赖"变成"可重复的实验变量"。

## 统一端点与模式

对外是 OpenAI 兼容协议端点，**模式是路径的一部分，三类模式同时存在**：

| 路径模式 | 行为 |
|---|---|
| `/mode/forward/...` | 经 UpstreamService 解析 model 后转发到已验证的真实 Provider |
| `/mode/record/...` | 转发的同时录制轨迹并产出剧本 |
| `/mode/replay/...` | 按剧本确定性回放，不访问真实后端 |
| `/mode/replay-proxy/...` | 按剧本回放，同时裁剪请求经真实后端计时——sync 门控首包对齐真实 TTFT，async 仅测量 |
| `/mode/mixed/...` | 转发真实 Provider，同时按策略实时整形延迟 / 注入重尾扰动 |

以上为**默认组**端点；服务组端点形态为 `/groups/<group>/<mode>/...`。模式是否可用由 `gateway.router.mode_enable`（各模式布尔开关，未列出的模式视为禁用）配置（未启用路径返回 404）；旧裸路径 `/v1/chat/completions` 保留为"默认组 + 策略默认模式"别名。

## 服务组（Service Group）

服务组是**配置 / 剧本隔离单元**：一个组 = 一个独立策略 + 独立剧本集（创建时复制全局剧本集）+ 模式启用集合。Agent 绑定组端点后不再变更，测试者通过组级控制面（`/internal/groups/<id>/policy`、`.../scripts`）动态调整该组行为，其它组不受影响；组内录制会同步写回全局剧本集（全局为 master）。

## 剧本（Script）

录制产物称为"剧本"，存放在 `script_store.root`（默认 `data/scripts/<id>/`）。剧本包含：

- `meta`：id、名称、版本、来源会话、provider / model、标签
- `nodes`：匹配键（match_key）+ 录制响应（分块内容与时间戳）+ 权重

完整请求快照不参与匹配或回放，也可能包含敏感提示词、工具参数和重复的多轮上下文，因此不写入剧本。每个请求只保留回放所需的 `match_key`。

录制时默认生成 **prefix 匹配键**（消息内容拼接后的完整内容），也可手工制作 exact / structured 匹配键。匹配键类型见 [API 参考](api.zh.md#剧本文件格式)。

## 请求匹配

回放时把请求归一化为 `content_sig`（所有消息 content 拼接）与 `role_seq`，再从剧本节点中选一个：

- `exact` 节点：内容签名完全一致
- `prefix` 节点：请求以剧本前缀开头，多个节点命中时选择最长前缀
- `structured` 节点：按 model / 首条 role / 前缀组合打分

匹配类型由每个节点的 `match_key` 决定，不存在全局匹配模式。若不同类型同时命中，固定按 exact、最长 prefix、structured 的优先级选择。

所有剧本节点汇总成**全局索引**（trie / 结构化索引），匹配开销与剧本数量解耦：100K token 前缀匹配首 chunk p99 约 47ms，其中匹配段约 4.6ms；普通请求匹配开销 p99 约 0.02ms。索引按剧本集合指纹自动失效重建；**注意**：同一 id 的剧本文件被手工修改后，回放缓存不会自动刷新，需重启服务生效（见 [故障排查](troubleshooting.zh.md)）。

## 录制时延指标

- TTFT：请求发出到首个有效输出到达的时间。
- 输出持续时间：首个到末个有效输出的到达时间，按微秒保存。
- TPOT：输出持续时间除以 `output_tokens - 1`；输出 token 数来自 Provider usage，不使用 SSE chunk 数近似。

Provider 未返回可靠 token usage、输出不足两个 token，或无法观测有效输出持续时间时，TPOT 为未测得，不写成 0。

## 流量整形

整形决定每个 chunk 的到达时间，共三档：

| 档位 | 行为 | 适用 |
|---|---|---|
| `direct` | 固定 TTFT / TPOT（毫秒） | 最简单的节奏控制 |
| `model` | 模型化计算：队列并发、KV 缓存命中、前缀长度、PD 分离 | 模拟推理服务负载特征 |
| `recorded` | 按录制时逐 chunk 时间戳回放 | 保真度最高 |

整形参数可：

- 启动时配置（`replay.shaping.*`）
- 运行期通过 `PUT /internal/policy`（默认组）或 `PUT /internal/groups/<id>/policy`（服务组）热调（direct / model 参数与匹配策略均可热切换）
- 逐流通过请求头 `x-mockllm-ttft-ms` / `x-mockllm-tpot-ms` 覆盖（FR-05 逐流独立）

`model` 档还带有**负载感知**：在飞请求并发数超过队列上限时按超出比例放大 TTFT，模拟真实服务排队。

## 探针同步回放（replay-proxy）

`replay-proxy` 是回放档的增强：响应内容仍 100% 来自剧本，但由真实 MaaS 的实测时序驱动输出（`[replay.probe]` / 组策略 `probe` 段）：

| 探针模式 | 行为 |
|---|---|
| `sync` | chunk_0 等真实首包再发（Agent 侧 TTFT 与真实后端对齐）；真实流尾后按 `sync_tail` 发剩余剧本（`burst` 默认一次性发完） |
| `async` | 响应按原整形节奏输出，探针仅并行测量，不打乱响应 |

探针请求会被裁剪：`max_tokens=1`、按 `strip_tools` 剥离工具集；只计时、不录制、不计费。失败/超时按 `on_error` 回退为普通回放或直接失败。探针并发受 `max_concurrency` 限制（启动期配置）。遥测事件 `replay.probe` 携带 t0/t1/t2/t2_end 四个时间点（收到请求 / 转发发出 / 真实首包 / 真实流尾）。

## 故障注入

在回放档上，可以叠加以下扰动（`replay.fault` / 运行策略 `fault`）：

- `heavy_tail_ms` + `heavy_tail_prob`：以概率给非首个 chunk 叠加额外延迟（重尾）
- `mid_stream_after`：指定 chunk 后插入约 1s 停顿
- `reset_after`：指定 chunk 后提前断流（`connection reset`）
- `error_code`：直接返回注入的错误响应（如 `rate_limit_exceeded`）

`mixed` 模式支持 real-time 整形与重尾扰动；断流 / 错误码类故障目前只在 replay 档生效。

## 治理

- **限流**：令牌桶（`proxy.governance.rate_per_sec` / `burst`），作用于转发路径，超限返回 `rate limited`
- **计费**：按响应字符数折算 token 计数（初版仅计数，查询接口后续版本提供）
- **Upstream 管理**：运行时支持多个已验证连接；注册/修改时真实读取模型目录，forward 与 replay probe 共用同一解析结果
- **凭据隔离**：环境变量只保存引用名，托管 Key 只写且不经读取 API 返回
- **账号池**：配额主体与多账号调度仍为后续扩展，不与 Upstream 连接管理混为一体
- **鉴权**：`gateway.auth.enabled` 已预留，初版不校验（NoopAuth）

## 遥测与校准

所有容器（gateway / proxy / recorder / replay）把事件写入统一 **NDJSON** 遥测流（默认 `data/telemetry.ndjson`）。事件带 `ts_us` / `session_id` / `request_id` / `container` / `kind` / `detail` / `group`（默认组为 `default`），可按 `request_id` 关联还原一次请求的完整轨迹、按 `group` 聚合分析。事件清单见 [API 参考](api.zh.md#遥测事件)。

`GET /internal/calibration` 可测量框架自身定时误差（samples / mean / p99 / max）；对照录制时间戳与回放实测时间戳可得到漂移报告，用于验证保真度。

## 版本与跨 Provider

录制自动按 id 递增版本（`v1` → `v2`），同一会话再次录制会生成新版本，回放始终取最新版本。剧本可在 openai / anthropic / custom 三种格式间导入导出，便于跨 Provider 复用。
