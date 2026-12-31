# 剧本同 key 多候选与选择策略（Key-List Candidate Select）时序图

<!--
描述 match_key 对应跨剧本候选列表时的匹配流程与选择策略。
-->

> 图中调用均为伪代码，仅表达接口语义（如 `idx.candidates(req)`、`select(policy, candidates)`），不代表真实函数签名。

## ① 候选匹配与选择

```mermaid
sequenceDiagram
    autonumber
    participant Agent as Agent
    participant Engine as ReplayEngine
    participant Index as GlobalIndex
    participant Select as 候选选择器

    Agent->>Engine: stream(ctx, req, raw)
    Engine->>Index: idx.candidates(normalized)
    Index-->>Engine: 候选列表（同 key 跨剧本，稳定排序）
    Engine->>Select: select(policy, candidates, seed)
    Select-->>Engine: 命中 (script_id, node_idx) + weight
    Engine-->>Agent: 该剧本响应（telemetry 含 candidates/select）
```

## ② 选择规则

```mermaid
flowchart TD
    A["ReplayEngine::stream"] --> B["idx.candidates(req)<br/>按节点语义定位 match_key 等价类"]
    B --> B1{"候选列表为空?"}
    B1 -->|"是"| M["no_match → 回退策略"]
    B1 -->|"否"| C{"候选数 > 1?"}
    C -->|"否"| D["唯一命中，直接回放"]
    C -->|"是"| E{"select 策略"}
    E -->|"latest"| F["稳定排序后的最后一个候选（默认）"]
    E -->|"first"| G["稳定排序后的第一个候选"]
    E -->|"weighted"| H["按节点 weight 随机加权（种子可复现）"]
    E -->|"seed"| I["确定性随机（seed + content_sig）"]
    F --> J["emit replay.match{candidates, select}"]
    G --> J
    H --> J
    I --> J
    J --> K["按选中剧本正常回放 / 整形 / 探针"]
```

关键语义：

- 候选来源仅**跨剧本**（不同 id 带相同 match_key）；同一 id 内同 key 的录制替换节点并保持版本，不产生同剧本重复候选。
- structured 匹配先按得分确定一个 key 等价类；不同 structured key 即使得分相同也不合并，选择索引稳定顺序下的首胜 key，随后才在该 key 的跨剧本候选中执行 select；
- 候选列表按 `(created_at_us, id)` 稳定排序，保证同种子 / 同候选集下选择可复现；
- `latest` 选择稳定排序后的最后一个候选，`first` 选择第一个。单候选直接回放。
- 配置 `replay.matcher.select`（启动）与 `RuntimePolicy.matcher_select`（运行期热调，默认组 / 服务组独立）；
- `weighted` 使用节点的 `weight` 字段；`seed` 复用 `replay.seed` + **请求内容签名（content_sig）**作种子——同一请求内容可复现同一选择；
- 打点：`replay.match` 包含 `candidates`（候选数）与 `select`（策略 + 命中 weight），便于审计选择依据；
- 与 miss 回退正交：候选列表为空仍走 `no_match` → 剧本缺失回退链路（`replay.fallback`）。
