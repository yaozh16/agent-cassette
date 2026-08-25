# 剧本缺失回退转发（Replay Miss → Forward Fallback）时序图

> 本文档：用序列图说明回放阶段未匹配到节点，或索引已命中但选中剧本二次加载失败时的真实转发回退链路——现状失败路径、目标回退路径与决策细节，用于对齐 replay/engine 与 proxy 之间的回退端口设计。索引构建、仓库枚举或批量加载失败属于仓库级故障，不在回退契约内。
> 图中调用均为伪代码，仅表达接口语义（如 `idx.find(req, strategy)`、`fallback.stream(ctx, req, raw)`），不代表真实函数签名。

## ① 现状：剧本缺失直接失败（默认行为保持）

```mermaid
sequenceDiagram
    autonumber
    participant Agent as Agent
    participant Engine as ReplayEngine
    participant Matcher as 全局索引
    participant Loader as ScriptLoader

    Agent->>Engine: stream(ctx, req, raw)
    Engine->>Matcher: idx.find(normalized, strategy)
    Matcher-->>Engine: None（无剧本 / 未命中）
    Engine-->>Agent: 502 no script node matched

    Note over Engine: 或匹配成功但 Loader 加载失败 → 同样 502
    Engine->>Loader: load_latest(script_id)
    Loader-->>Engine: Err（文件缺失/损坏）
    Engine-->>Agent: 502
```

## ② 目标：miss → 回退真实转发（on_miss=forward）

```mermaid
sequenceDiagram
    autonumber
    participant Agent as Agent
    participant Engine as ReplayEngine
    participant Fallback as 剧本缺失回退
    participant Fwd as ForwardBackend (proxy)
    participant MaaS as 真实 MaaS

    Agent->>Engine: stream(ctx, req, raw)
    Engine->>Engine: idx.find 无候选 / 选中后的 load_latest 失败
    Engine->>Fallback: decide(on_miss, fallback_backend, reason)
    Fallback-->>Engine: telemetry replay.fallback{reason}
    Fallback->>Fwd: stream(ctx, req, raw)（原样转发，不裁剪）
    Fwd->>MaaS: 真实请求
    MaaS-->>Fwd: 真实响应流
    Fwd-->>Fallback: BackendStream
    Fallback-->>Engine: 透传
    Engine-->>Agent: 真实响应
```

## ③ 决策细节

```mermaid
flowchart TD
    A["ReplayEngine::stream"] --> A1["ensure_global()"]
    A1 -->|"仓库/索引错误"| X["直接返回错误，不回退"]
    A1 -->|"Ok"| B{"idx.find 命中?"}
    B -->|"否"| C{"policy.fallback.on_miss<br/>== forward 且已接线?"}
    B -->|"是"| D["load_latest(id)"]
    D -->|"Err"| C
    D -->|"Ok"| E["正常回放 / 整形 / 探针链路"]
    C -->|"否"| F["保持 502（现状语义）"]
    C -->|"是"| G["emit replay.fallback<br/>reason=no_match / load_error"]
    G --> H["fallback.stream(ctx, req, raw)<br/>原始请求体原样转发"]
    H --> I["透传真实响应（不裁剪 / 不探针 / 不计数）"]
```

关键语义：

- 触发条件两类：`no_match`（匹配不到节点，含空剧本集 / 候选集为空）与狭义 `load_error`（索引命中并选定候选后，`load_latest(selected_id)` 二次加载失败）；`ensure_global()` 内的仓库枚举、索引构建和批量加载错误直接返回，不受 `on_miss` 控制；
- 端口复用 `gateway::router::LlmBackend`（回退后端由组合根注入 `ForwardBackend`），replay 不感知 proxy 实现，与 `ProbeClient` 依赖倒置形态一致；
- 配置 `replay.fallback.on_miss`（`error` / `forward`），启动配置在 `ReplayConfig`、运行期热调在 `RuntimePolicy`，默认 `error` 保持现状；
- 回退转发使用原始请求体，不裁剪、不强制录制；转发流不包 `CountedStream`（`in_flight` 只服务回放整形）；
- `replay-proxy` 档同样生效（miss 时探针失去剧本载体，直接转发）；服务组由 `GroupControl` 注入同一转发后端、组策略独立热调；
- 防递归：组合根只注入真实转发后端；转发失败不再二次回退。
