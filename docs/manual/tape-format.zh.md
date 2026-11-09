# 磁带数据格式说明

> 适用版本：agent-cassette-yzh（schema v1）· 更新：2026-10-29（画像字段与行为 sidecar）
> 相关文档：[concepts.zh.md](concepts.zh.md)（概念总览）、[api.zh.md](api.zh.md)（控制 API）

---

## 1. 总览：磁带与行为 sidecar

cassette 网关按 **session（磁带 ID）** 组织磁带目录。LLM 对话轨迹是磁带主体；
AcTrail 行为观测摘要以 sidecar 文件存于同一目录（不参与版本 / 索引 / 修订）：

```
容器内 /app/data/
└── scripts/<session>/                 ← 磁带目录（LLM 对话轨迹 + 行为 sidecar）
    ├── v1.meta.json                   # 元数据 + 归一化请求样本
    ├── v1.nodes.jsonl                 # 逐节点追加（每行 = 一个 LLM turn）
    ├── tool-profile-record.json       # 行为 sidecar（录制侧，AcTrail 捕获/归档）
    ├── tool-profile-replay.json       # 行为 sidecar（回放侧，可选）
    └── hook-plans 亦存于 data/ 全局路径
```

| 层 | 承载内容 | 产生方式 |
|---|---|---|
| LLM 磁带 | `POST /mode/<mode>/sessions/<session>/v1/chat/completions` 的对话轨迹（请求内容前缀匹配） | 录制时网关自动落盘 |
| 行为 sidecar | agent 进程树的执行时间片（tool exec→exit、agent 本体与处理残段） | `POST /internal/scripts/{id}/actrail-capture` 原生捕获，或外部 runner `PUT /internal/scripts/{id}/tool-profile` 归档 |

路由约定（URL 路径承载控制信息，Agent 零侵入）：

```
http://<gateway>:8080/mode/record/sessions/<session>/v1/chat/completions
                        └──┬───┘ └──────┬─────┘
                        录制/回放   session = 磁带 ID（即 task.json 的 record.tape_id）
```

---

## 2. 概念映射：session / turn / step

| 概念 | 在磁带中的载体 | 说明 |
|---|---|---|
| **session** | 磁带目录名 + `meta.source_session` + URL `/sessions/<id>/` | 一次录制会话。录制时由 URL 指定（如 `mcp-memory-ctr`）；回放时 opencode 内部生成的 `ses_xxx` 不参与匹配（回放 URL 用同一磁带 ID） |
| **turn（LLM 轮次）** | `v1.nodes.jsonl` 的一行节点 | 一次完整的 LLM 请求→流式响应交换。第 N 轮请求的 `content_sig` 以第 N-1 轮为基础增长（追加新消息） |
| **step（agent 步骤）** | sidecar `tool_spans` / `agent_spans` | 两次 turn 之间的工具执行与 agent 状态：tool span = 非根子进程 exec→exit；agent processing = 自身工作残段，阻塞等待不落盘（与 LLM/tool 片重合，泳道留白表达）。真实单线程 agent 下工作与空白严格交替，重叠即数据异常的显形 |
| **chunk（token 帧）** | `response.chunks[i]` | 流式响应的单帧：`{delta, ts_ms, tool_calls?}`，`ts_ms` 是相对首帧的时延（回放节奏依据） |

> **turn 与消息数的关系**：第 N 个 turn 的请求包含约 `1 + 2N` 条消息
> （system + N 轮 user/assistant 往返），因此 `content_sig` 随轮次单调增长——
> 这正是前缀匹配可行的原因。

---

## 3. LLM 磁带

### 3.1 `v1.meta.json` — 元数据

```jsonc
{
  "meta": {
    "id": "timecheck-ctr",          // 磁带 ID（= URL session）
    "name": "my-api GLM-5.3",       // "<provider> <model>" 展示名
    "version": 1,                   // schema 版本（对应文件名 v1.*）
    "created_at_us": 1793150059388433,
    "node_count": 5,                // 节点数（= turn 数）
    "source_session": "timecheck-ctr",
    "provider": "my-api",
    "model": "GLM-5.3",
    "tags": []
  },
  "revision": 5,                    // 持久化修订号（控制 API 乐观并发控制用，
                                    // 每次编辑/追加递增；录制追加也计入）
  "request_raw": {                  // 录制侧归一化请求样本（首节点的原始请求，
                                    // 供磁带编辑器回放/诊断；不参与匹配）
    "model": "GLM-5.3",
    "messages": [ ... ],
    "stream": true,
    "max_tokens": 32000
  }
}
```

### 3.2 `v1.nodes.jsonl` — 逐 turn 节点（核心）

每行一个节点，追加顺序 = 轮次顺序。完整 schema：

```jsonc
{
  "match_key": {
    "type": "prefix",               // 匹配类型：prefix | structured
    "value": "<本 turn 请求的 content_sig>"  // 见 §3.3，随轮次增长
  },
  "response": {
    "chunks": [                    // 流式帧序列（回放按序播放）
      {
        "delta": "<增量文本>",
        "ts_ms": 0,                // 相对首帧时延（ms），回放节奏依据
        "tool_calls": [ ... ]      // 可选：本帧携带的工具调用（OpenAI 协议格式）
      }
    ],
    "ttft_ms": 5130,               // 首 token 时延（回放侧透传给观测层）
    "tpot_ms": 11.2,               // 每 token 时延（录制侧统计值）
    "prompt_tokens": 615,          // 上游 usage 计量（回放侧透传）
    "cached_tokens": 512,
    "output_tokens": 369,
    "output_duration_us": 4125211, // 输出阶段真实时长
    "finish_reason": "tool_calls", // 终止语义（末帧带工具调用时为 tool_calls；可缺省=旧磁带）
    "started_at_us": 1793150059388433, // 请求到达网关的绝对时刻（epoch 微秒；仅画像用）
    "total_duration_us": 4602521      // 请求发出到流结束总耗时（微秒；仅画像用）
  },
  "hook": { ... },                 // 可选：请求钩子映射（RequestHookMapping）
  "weight": 1.0                    // 多节点命中同一前缀时的选择权重（配合 seed 加权随机）
}
```

**字段演进**：`started_at_us` / `total_duration_us` 为 2026-10-29 新增（负载画像
时间轴的数据源：LLM 片优先取磁带节点绝对时刻合成，网关与 actraild 同主机内核
时钟对齐）。仅画像消费、回放不读取。schema 未启用 `deny_unknown_fields`，
旧磁带缺省时画像按明细列出但不参与分位数/并发统计。

**为什么有 `weight`**：录制/回放环境差异可能催生同前缀的多条响应（如不同任务阶段
的相似请求）。匹配器先取**最长前缀命中集合**，再按 `weight` 加权随机选一（seed 由
policy.seed 与请求 content_sig 派生，保证同一请求多次回放选中同一节点）。

### 3.3 `match_key` 的构造与匹配规则

`content_sig`（匹配键）由请求消息内容派生（[normalized.rs]）：

```
content_sig = normalize_volatile( concat(每条消息的 content) )
```

- **拼接**：按消息顺序拼接全部 content 文本（不含 role 边界标记）
- **归一化白名单**（噪声感知，仅处理每次运行必然漂移的形态）：
  - `Today's date: ...` 行 → `<DATE>`（harness 注入的当日日期）
  - `<current_date>...</current_date>` → `<DATE>`
  - `Ran N tests in X.XXXs` → 耗时值归一化（测试数量 N 保留）
  - unittest/Django 测试进度行（`.sxE` 串）→ `<TEST_PROGRESS>`
  - 源码、lock 文件等静态内容中的日期字面量**不归一化**（原样保留，避免误伤）
- **回放匹配**：新请求计算 content_sig 后在节点索引上做**最长前缀匹配**
  （`req.content_sig.starts_with(node.match_key.value)`），
  精确命中优先于前缀命中
- **退化路径**：content_sig 为空时退化为 `structured` 键
  （`{model, first_role, prefix}`）

> 由此，第 N 轮回放请求天然命中第 N 个节点：录制到第 N 轮时磁带追加了完整
> content_sig，而回放到第 N 轮时请求内容与录制逐字一致（经归一化后），
> 前缀匹配唯一命中最长节点。

---

## 4. 行为 sidecar（tool-profile-record / replay）

AcTrail 观测的 agent 行为摘要。两条产生路径，落盘格式一致：

- **原生捕获**：录制/回放结束后 `POST /internal/scripts/{id}/actrail-capture`，
  网关从 actrailweb REST API（`[recorder.actrail.capture] api_url`）按 trace 名
  （约定 record = session id，replay = `{session id}-replay`，可显式指定）拉取
  trace，转换为 sidecar 归档。
- **外部归档**：runner 从 AcTrail 提取摘要后 `PUT /internal/scripts/{id}/tool-profile`。

```jsonc
{
  "mode": "record",                 // record | replay（决定落 tool-profile-{mode}.json）
  "trace_id": "trace-42",           // actrailweb trace 标识
  "captured_at_us": 1793150400000000,
  "t0_us": 1793150059388433,        // trace 首事件绝对时刻（epoch 微秒）
  "session_span_us": 53000000,      // trace 末事件 - t0
  "llm_spans": [                    // LLM 片（相对 t0 微秒偏移）
    { "start_us": 5000, "end_us": 13000 }
  ],
  "tool_spans": [                   // 非根子进程 exec→exit（agent 的工具执行）
    {
      "label": "/usr/bin/git",      // exec 摘要（末次 exec = 当前镜像）
      "tool_type": "git",           // exec basename 归一（sh/zsh/dash/ash→bash；未识别 other）
      "start_us": 14000, "end_us": 21000,
      "duration_ms": 7.0
    }
  ],
  "agent_spans": [                  // agent 泳道
    { "kind": "root", "start_us": 0, "end_us": 5462936 },         // 存活包络（并发统计用）
    { "kind": "processing", "start_us": 405000, "end_us": 410000 } // 自身工作（解析/规划/编排）；阻塞等待不落盘（与 LLM/tool 片重合，泳道以留白表达）
  ]
}
```

兼容性：字段松散解析，旧版 sidecar（无 `agent_spans` / `tool_type`）可无损读取
（type 缺省 `other`，agent 泳道为空）。sidecar 随磁带目录删除级联清理，不参与
版本 / 索引 / 修订。

**归因分类（消费侧）**：sidecar 是原始观测存档，不做写入期清洗；画像端点
（第 5 节）在计算时对 `tool_spans` 重新归因，只有真实工具执行进入 tool
维度——agent 宿主进程自身的全程包络片（如 opencode，覆盖 root 存活包络
95% 以上）归 agent 泳道，LLM 等待期间的后台执行（如文件监控触发的 git，
时间片完全落在 LLM 请求区间内）单独计入 `tool.framework` 统计并以泳道
留白表达。跨 LLM 边界的时间片保守保持工具归类。

**可移植性**：`GET /internal/scripts/{id}/export` 的单 JSON 信封可选携带
`tool_profile`（磁带的 AcTrail 行为 sidecar），`POST /internal/scripts`
导入时一并还原落盘——一个 JSON 即自包含的完整任务资产（LLM 轨迹 + 行为
轨迹）；无 sidecar 的磁带导出时该字段不出现，旧导出件导入行为不变。

---

## 5. 画像端点：三泳道合并分析

`GET /internal/scripts/{id}/profile` 合并磁带节点与录/放两侧 sidecar：

- **LLM 泳道**：磁带节点 `started_at_us` + `total_duration_us`（微秒精度）
- **Tool 泳道**：sidecar `tool_spans` 中归因为真实工具执行的片（单色；
  种类见悬停与种类分析面板）；根进程包络与 LLM 等待期间的后台执行不进入
  本泳道（前者由 Agent 泳道 root 片表达，后者计入 `tool.framework`）
- **Agent 泳道**：sidecar `agent_spans` processing（绿=自身工作），空白即阻塞
  等待（等 LLM / 等工具），工作与阻塞在泳道上直接可辨
- **统计**：逐轮 tool 归组、按种类聚合（次数/总时长/占比/均值）、分位数
  （ttft / tpot / 总耗时 / 到达间隔 / tool 时长）、扫描线最大并发、时间归属
  （LLM 生成 / tool 执行 / agent 处理 / 未覆盖）

录制开关：`GET/PUT /internal/actrail-preference`（持久化 `data/actrail-preference.json`，
runner 录/放前查询以决定是否用 `actrailctl launch` 包装 agent；前端「剧本管理」页
提供同款开关，「磁带画像」页提供原生捕获按钮）。

---

## 6. 回放时序：磁带数据如何变成流

```
回放请求到达（/mode/replay/sessions/<id>/...）
  → 归一化 content_sig → 最长前缀匹配 + weight/seed 选节点
  → 按 chunks[i].ts_ms 节奏逐帧播放 delta（保真录制时延形态）
  → 尾部补帧（engine.rs build_tail_events）：
      1. finish 帧 {delta:{}, finish_reason: <节点 finish_reason 或推断>}
      2. usage 帧（仅当请求 include_usage 且磁带有计量）
      3. [DONE]
  → 无真实上游依赖；磁带耗尽后的新请求触发 loop 防护（harness 兜底强杀）
```

## 7. MCP 磁带（双传输网关平面）

LLM 磁带之外的第二类平面：MCP 工具调用的录制 / 回放。两种传输共用同一
磁带格式与内容寻址核心，按 agent 的接入方式二选一：

**stdio**（本地 server）—— agent 的 mcpServers 配置指向 shim 子命令：

```
"memory": { "command": "agent-cassette",
            "args": ["mcp", "--mode", "record", "--session", "<tape-id>",
                     "--api", "http://<gateway>:8080",
                     "--", "npx", "-y", "@modelcontextprotocol/server-memory"] }
```

- 录制：shim 派生真实 MCP server 为子进程，stdio 逐行直通（不挡道）；
  每帧异步上报 `POST /internal/mcp/sessions/{id}/frames`，网关按 JSON-RPC
  id 配对落带
- 回放：`--mode replay`（无 `--` 子命令），每个请求经
  `POST /internal/mcp/sessions/{id}/call` 内容寻址匹配

**Streamable HTTP**（远程 server，2025-03-26）—— agent 的 remote url 直接
指向网关（零 shim）：

```
"memory": { "url": "http://<gateway>:8080/mcp/record/sessions/<tape-id>/mcp" }
```

- 录制前经控制面注册真实上游：
  `PUT /internal/mcp/http/sessions/{id}/upstream {"url": "https://real/mcp"}`
- 录制：网关把 POST 透明转发上游并观测——JSON 响应整体中继配对，
  SSE 响应**逐事件中继 + 逐事件观测**（事件间隔即录制时延）；通知 202；
  GET（server 主动通道）透传；Mcp-Session-Id 透传上游签发值
- 回放：`/mcp/replay/sessions/{id}/mcp`——内容寻址匹配（同 stdio 核心）；
  JSON 按录制时延应答，SSE 逐事件按录制间隔回放；id 改写为回放请求的
  id；initialize 合成会话头；GET 405（无 server 主动消息）、DELETE 200

**匹配与时延（两传输共用）**：tools/call 按（工具名 + canonical 参数
JSON，键序无关），其余方法按 method；同键多次调用 FIFO 顺序消费；未命中
合成 error（-32003）。时延策略 `[mcp] replay_timing = "recorded"`（按录制
时长回放）或 `"instant"`（立即返回）。

```
data/mcp/<session>/
├── v1.meta.json     # session_id / version / call_count
└── v1.calls.jsonl   # 每行一次调用：{method, request_raw, response_raw,
                     #   started_at_us, duration_us, tool_call{name,
                     #   canonical_args}, is_error, http{content_type,
                     #   events[{data, delay_ms}]}}
```

`http` 字段仅 Streamable HTTP 录制出现：`content_type` 标记响应形态
（json / sse），`events` 为 SSE 事件序列（`delay_ms` 相对上一事件，首
事件即请求→响应时延）。stdio 平面缺省。

与负载画像的联动：调用记录自带微秒时刻与时长，可作为 MCP 工具片并
入画像时间线（补上 AcTrail exec→exit 视角对 MCP server 进程内工作的
盲区）。

---

## 8. 观测侧对照（actrail-kv 轨迹直推）

LLM 磁带的 turn 结构与 actrail-kv receiver 采集的轨迹一一对应（`[recorder.actrail]`
导出方向，可选部署）：

| 磁带 | receiver 轨迹 |
|---|---|
| 节点 N（turn） | trace 中第 N 条请求记录（`/trace?session=` 的 `rounds[N]`） |
| `match_key.value` | 对应请求 messages 内容（逐消息 sha256 指纹比对的基础） |
| `response.usage` 字段 | body 的 `_actrail_response_usage` 保留字段（tokens/ttft 透传） |
| `meta.source_session` | `x-actrail-session-key`（录制侧同 ID；回放侧为 opencode 内部 `ses_xxx`） |

[normalized.rs]: ../../src/common/contracts/request/normalized.rs
