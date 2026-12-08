# 回放执行模式序列图

<!--
本文档：用三类序列图说明回放引擎的响应执行差异——普通回放、异步探针（仅测量）、同步探针（真实时序门控），用于对齐整形层“计划 → 执行”接口设计。
-->

普通回放按整形计划定时输出剧本；异步探针在回放基础上并行测量真实 MaaS 时序但不门控响应；同步探针以真实首包/流尾门控剧本输出，使 Agent 侧 TTFT 与真实后端对齐。

> 图中调用均为伪代码，仅表达接口语义（如 `plan(node, ctx)`、`probe(trim(req), spec)`），不代表真实函数签名。

## ① 普通回放（无探针）

```mermaid
sequenceDiagram
    autonumber
    participant Agent as Agent
    participant Engine as ReplayEngine
    participant Shaper as 整形器

    Agent->>Engine: stream(ctx, req, raw)
    Engine->>Engine: match(req) → (script_id, node)
    Engine->>Shaper: plan(node, ctx)
    Shaper-->>Engine: ResponsePlan::Timed(tail)
    Engine->>Engine: fault.inject(tail)
    loop 逐 chunk 定时
        Engine-->>Agent: chunk_i（按 tail[i] 定时）
    end
    Engine-->>Agent: [DONE]
```

## ② 异步探针（仅测量，响应不门控）

```mermaid
sequenceDiagram
    autonumber
    participant Agent as Agent
    participant Engine as ReplayEngine
    participant Shaper as 整形器
    participant Probe as ProbeClient
    participant MaaS as 真实 MaaS

    Agent->>Engine: stream(ctx, req, raw)
    Engine->>Shaper: plan(node, ctx)
    Shaper-->>Engine: ResponsePlan::Probe(async, tail)
    Engine->>Probe: probe(trim(req), spec)
    Note over Engine: t1 = 转发发出
    Probe->>MaaS: 转发已裁剪请求（max_tokens=1）
    par 响应与探针并行
        loop 逐 chunk 定时
            Engine-->>Agent: chunk_i（按 tail 节奏，不等待探针）
        end
        Engine-->>Agent: [DONE]
        MaaS-->>Probe: 首包
        Note over Probe: t2 = 真实首包
        MaaS-->>Probe: 流尾
        Note over Probe: t2_end = 真实流尾
    end
    Probe-->>Engine: ProbeHandle
    Note over Engine: 记录 t1 / t2 / t2_end（仅测量，不门控）
```

## ③ 同步探针（门控：首包对齐真实 TTFT，流尾后发尾段）

```mermaid
sequenceDiagram
    autonumber
    participant Agent as Agent
    participant Engine as ReplayEngine
    participant Shaper as 整形器
    participant Probe as ProbeClient
    participant MaaS as 真实 MaaS

    Agent->>Engine: stream(ctx, req, raw)
    Engine->>Shaper: plan(node, ctx)
    Shaper-->>Engine: ResponsePlan::Probe(sync, tail)
    Engine->>Probe: probe(trim(req), spec)
    Note over Engine: t1 = 转发发出
    Probe->>MaaS: 转发已裁剪请求（max_tokens=1）
    MaaS-->>Probe: 首包
    Note over Probe: t2 = 真实首包
    Probe-->>Engine: first_byte 信号
    Engine-->>Agent: chunk_0
    Note over Engine: t3 = 首包对齐（t3 ≈ t2 + ε）
    MaaS-->>Probe: 流尾
    Note over Probe: t2_end = 真实流尾
    Probe-->>Engine: stream_end 信号
    Engine-->>Agent: 剩余剧本 chunk（sync_tail=Burst，一次性发完）
    Engine-->>Agent: [DONE]
```
