# 回放锁带：per-chain 游标按序匹配设计

> 状态：已实现（v3，漂移容忍：sequential 顺序步进 + 链根归属）。replay_lock 11 个 e2e 全绿，全量 69 过（串行，真实 LLM 环境失败已修复），零回归。
> 前置阅读：[03-code-layout-design.zh.md](03-code-layout-design.zh.md)、[05-roadmap.zh.md](05-roadmap.zh.md)

---

## 1. 问题：前缀匹配的三种偏移形态

当前回放匹配**完全无状态且全局**（GlobalIndex 装所有磁带所有节点，session_id 只进遥测不参与匹配），每个请求独立做 `content_sig → 全局最长前缀 → 选择策略`。

```
形态 1（带内偏移）：请求含未归一化的易变字段
  请求2'内容漂了 → 最长前缀退回命中更短节点 → 返回错误响应
  → agent 上下文被污染 → 后续请求必然 miss → 全链崩

形态 2（跨带串扰）：两条磁带有公共前缀（同任务录了两遍）
  "latest"策略选中磁带B，agent 其实属于磁带A → 整个 session 回错带

形态 3（重试错位）：上下文已污染后重试 → 命中错节点
```

**根源**：把"选带"和"走带"两个问题都压给了内容寻址。"选带"适合内容寻址（一次决策），"走带"适合顺序消费（N 次执行）。

## 2. 方案：锁带 + per-chain 三阶段匹配

### 核心数据结构

磁带内的节点按前缀结构**天然形成独立链**——每条链 = 一条对话流：

```
磁带（物理存储按录制到达序）：[P1] [A1] [A2] [P2] [B1] [P3]

前缀树视角（按内容自动分链）：

parent 链:   P1 ──→ P2 ──→ P3
              └── A1 ──→ A2 ──→ A3
                   └── B1
```

`LockedSession` 维护**每条链一个位置提示**（非全局单游标）：

```rust
struct ChainPosition {
    last_matched: usize,  // 该链最近命中的节点（链归属判定用）
    next: usize,          // 该链下一个待尝试的节点（链内导航，非索引+1）
}
```

### 匹配流程

```
请求到达 (URL 含 /sessions/{tape}/{instance}/)
                            │
                            ▼
     ┌── Phase 1: per-chain 游标（严格归属）───────────┐
     │  for 每条 chain position:                        │
     │    链归属检查：请求.sig 以该链 last_matched 的   │
     │              key 为前缀？否 → 跳过该链            │
     │    游标检查：请求.sig 以 node[next].key 为前缀？  │
     │      是 → 返回 node[next]（tier=cursor）          │
     │    重试检查：请求.sig == node[last_matched].key？ │
     │      是 → 返回 node[last_matched]（tier=retry，   │
     │            幂等，不推进）                          │
     │    顺序检查：next < len（游标未越界）？            │
     │      是 → 返回 node[next]（tier=sequential，      │
     │            信任游标，容忍内容漂移；                │
     │            仅前缀键链启用——Exact/Structured 键的   │
     │            归属判定恒真，不得据此吞未命中请求）      │
     │      否（next ≥ len）→ 该链已耗尽，跳过           │
     └────────────────────┬──────────────────────────────┘
                          │ 严格归属无链认领
                          ▼
     ┌── Phase 1b: per-chain 游标（漂移容忍归属）────────┐
     │  for 每条 chain position:                          │
     │    严格归属可判定 → 跳过（已在 Phase 1 处理）        │
     │    链根归属：请求.sig 以链根 key（基础提示词，       │
     │      稳定无易变内容）为前缀？否 → 跳过该链           │
     │    next < len？                                    │
     │      是 → 直接信任游标，返回 node[next]              │
     │      （tier=sequential；游标/retry 内容检查在漂移    │
     │       归属路径下数学上不可达——node[next].key 以      │
     │       last_matched.key 为前缀，请求连更短的          │
     │       last_matched.key 前缀都不满足）                 │
     │      否 → 该链已耗尽，跳过                          │
     └────────────────────┬──────────────────────────────┘
                          │ 所有链都未命中（或全部耗尽）
                          ▼
     ┌── Phase 2: 带内重同步 ─────────────────────────────┐
     │  在锁定磁带内做内容寻址（最长前缀命中）              │
     │  找到 Q → 返回节点[Q]（tier=resync）                 │
     └────────────────────┬──────────────────────────────┘
                           │
                           ▼
     ┌── Phase 3: chain 归属 ─────────────────────────────┐
     │  Q 的 key 以某条链的 last_matched 的 key 为前缀？   │
     │    是 → 更新该链位置（continuation）                │
     │    否 → 新建一条链（subagent spawn）                │
     └────────────────────┬──────────────────────────────┘
                           │ Phase 2 全 miss
                           ▼
               ┌──────────────────────────┐
               │ fallback                 │
               │   error / forward        │
               │   + 遥测 tier=miss       │
               └──────────────────────────┘

     ⚠ 已知边界：磁带耗尽后的重走循环
     ─────────────────────────────────────
     链耗尽后客户端若继续请求（真 agent 场景实测：辅助请求错位
     导致结束语被错误消费，主循环不停）：

       耗尽 → Phase 2 最长前缀命中链根 node[0]
            → resync 回 node[0] → 从头重走 → 无限循环

     待设计（Plan A）：耗尽链的 resync 候选若为已走完的链根，
     应判 miss（502）而非重走——让跑飞的客户端被错误信号打停。
     实验依据：OpenCode+SWE-bench 真实任务录放（见迁移实验场
     RUNBOOK「OpenCode + SWE-bench」章节的已知边界表）。
```

### 关键设计决策

| 决策 | 理由 |
|---|---|
| **链归属检查**（Phase 1 前置） | 磁带内交错时节点索引不区分链——parent 链的 `next` 可能指向 subagent 节点，若不做归属检查会误吞 |
| **`next_in_chain` 而非 `idx+1`** | 磁带交错序中，链的下一个节点不一定是索引+1；`next_in_chain` 从当前节点向后搜索 key 前缀延续的节点 |
| **retry 精确匹配** | 前缀匹配会把下一轮请求（内容更长）误判为重试；精确匹配仅命中同请求重发。retry 必须在 sequential 之前检查（幂等优先于推进） |
| **sequential 顺序步进**（Phase 1 尾） | 链归属通过即信任游标返回 node[next]，即使精确匹配失败：内容漂移（tool 输出含时间戳等易变内容）不破坏序列推进，不退回内容搜索死循环回 node[0] |
| **Phase 1b 链根归属**（严格归属优先） | sequential 步进后 last_matched 的 key 内嵌录制期易变内容，严格归属对后续请求永久失效；链根 key（基础提示词）稳定，可接管归属。仅当严格归属无链认领时启用：非漂移的他链请求已在 Phase 1 被正确链认领，不会误吞。根归属通过后**直接信任游标**（不再试内容匹配）：链结构保证 node[next].key 以 last_matched.key 为前缀，而请求连 last_matched.key 前缀都不满足（严格归属已失败），游标/retry 内容检查在此数学上不可达 |
| **sequential 仅前缀键链** | Exact/Structured 键的归属判定恒真（非前缀语义），sequential 会吞掉任何未命中请求；这类链未命中走 Phase 2 内容寻址（miss → fallback） |
| **Phase 3 链归属** | resync 结果按前缀关系分配到已有链（continuation）或新建链（subagent spawn） |

## 3. 身份与并发

| 问题 | 解法 |
|---|---|
| 请求本身**没有** agent 标识 | runner 通过 URL 注入：`baseURL = http://gw:8080/mode/replay/sessions/{tape}/{instance}/v1` |
| 50 并发 agent 回同一磁带 | 各自 instance_id → 各自 LockedSession → 互不踩 |
| subagent 与 parent 请求 | 共用 URL 身份（同一 LockedSession），per-chain 位置提示各走各的链 |
| 没有 URL 身份时（`/mode/replay/v1`） | 降级到现有全局内容匹配（无状态幂等，并发安全，不抗漂移） |

游标模式是 **opt-in**：runner 想要精确走带就分配身份，想要简单压测就用原有路径。

## 4. Subagent 异步场景

| 场景 | 磁带内形态 | 匹配行为 | tier 分布 |
|---|---|---|---|
| **串行 subagent**（spawn 后等） | 连续块：P1 P2 A1 A2 A3 P3 | ①按序完美工作 | 全 cursor |
| **并行异步 subagent** | 交错序：P1 A1 B1 P2 A2 B2 | 新链首次到达走 ③resync，后续同链走 ①cursor | 每条链首次 resync，之后 cursor |
| **subagent 独立 session** | 各自独立磁带 | 各走各的，无问题 | 全 cursor |

**per-chain 消除了异步场景下的游标跳**：旧方案（单游标）交错时每次跳链都触发 resync；新方案每条链首次 resync 建链后，后续请求直接走该链的 cursor。

## 5. 实现

### 路由

```
POST /mode/replay/sessions/{tape_id}/{instance_id}/v1/chat/completions
```

BackendContext 新增 `replay_lock: Option<ReplayLock>`：

```rust
pub struct ReplayLock {
    pub tape_id: String,
    pub instance_id: String,
}
```

### ReplayEngine

`locked_sessions: RwLock<HashMap<String, LockedSession>>`，key = `{tape_id}/{instance_id}`。

`LockedSession` 含 `positions: Vec<ChainPosition>`（上限 16 条，超出淘汰最旧）与 `last_access_us: u64`（TTL 驱逐：超 10000 条会话时清理 10 分钟未活跃条目）。

链导航函数：
- `next_in_chain(script, current)` — 从当前节点向后搜索 key 前缀延续的节点（跳过其他链的交错节点）
- `node_continues_chain(script, node_idx, last_matched)` — 节点 Q 的 key 以 last_matched 的 key 为前缀
- `request_belongs_to_chain(script, last_matched, normalized)` — 请求 content_sig 以该链 last_matched 的 key 为前缀
- `chain_root_of(script, node_idx)` — 沿前缀祖先回溯到最短前缀节点（遥测用）

`stream()` 在 `replay_lock` 存在时走 `locked_match()`（Phase 1/1b 严格+漂移归属的游标匹配，Phase 2/3 带内重同步），否则走原有全局内容匹配（零改动）。找到节点后统一走 `serve_matched_node()`（hook → 整形 → 故障注入 → 流构建，原有逻辑不变）。

### 遥测

锁带模式的 `replay.match` 事件新增字段：

```json
{
  "mode": "locked",
  "tier": "cursor" | "sequential" | "retry" | "resync" | "miss",
  "script": "<tape_id>",
  "node": <node_idx>,
  "chain_root": <chain_root_node_idx>,
  "cursor_before": <int>,
  "cursor_after": <int>
}
```

tier 分布 = 调度确定性的直接度量：
- 全 cursor：完全确定（理想态）
- sequential：内容漂移容忍的顺序推进（链归属通过、精确匹配因易变内容漂移）；序列本身仍确定
- 每链仅首次 resync：正常的 subagent spawn
- 同链多次 resync：该链内部有调度不确定性
- miss：内容真漂了（归一化遗漏或 agent 行为变化）

## 6. e2e 覆盖

| 测试 | 验证点 |
|---|---|
| `locked_replay_walks_nodes_in_order` | 4 节点按序：① 命中每个 |
| `locked_replay_retry_is_idempotent` | 同请求重发返回同节点，游标不动 |
| `locked_replay_resync_on_out_of_order` | 跳序/回退/再前进，③ 正确命中 |
| `locked_replay_concurrent_instances_isolated` | 两实例各自走完磁带互不踩 |
| `unlocked_replay_still_works_with_global_matching` | 无锁路径不回归 |
| `locked_replay_emits_tier_telemetry` | 遥测含 tier=cursor |
| `locked_replay_subagent_interleaving_per_chain` | **两条独立对话链交错回放，per-chain 不跳，每个请求正确** |
| `locked_replay_interleave_tier_distribution` | **交错 tier 分布：cursor→resync(新链)→cursor→cursor（链内不跳）** |
| `locked_replay_sequential_on_content_drift` | **链内内容漂移：sequential 推进，序列不乱、不死循环** |
| `locked_replay_root_ownership_on_mid_chain_drift` | **链中部漂移（严格归属失效）：链根归属接管，[cursor, cursor, sequential, retry]** |
| `locked_replay_exact_keys_miss_instead_of_sequential` | **Exact 键链未命中 → 502，不被 sequential 吞** |

## 7. 已知边界

- **磁带耗尽后的重走循环**（真 agent 场景实测发现）：链耗尽后客户端继续请求 → Phase 2 最长前缀命中链根 node[0] → resync → 从头重走 → 无限循环。触发条件：辅助请求（title 生成等）错位导致结束语被错误消费，主循环不停。遏制手段：客户端出口封禁 + 辅助请求抑制 + 超时上限；根治 = Plan A（耗尽链的 resync 候选为已走完链根时判 miss），待设计
- **磁带耗尽**：链内 next 超出磁带末尾时 Phase 2 搜索不到 → miss → fallback
- **同根分叉链漂移歧义**：同一实例内多条链共享链根（同基础提示词分叉）且都已内容漂移时，Phase 1b 链根归属存在歧义（按 positions 顺序优先）；真实 subagent 链通常根提示词不同，不受影响
- **同 key 多次消费**：Phase 2 重同步取最长前缀首个命中（未做显式 FIFO 消费标记）；如需严格 FIFO，后续在 ChainPosition 加已消费位图
- **链数上限**：LockedSession 的 positions 上限 16 条（超出淘汰最旧）；极端场景（>16 个并行 subagent）会误淘汰
- **跨组隔离**：LockedSession key 未含 group（当前同一 (tape, instance) 在不同组间共享）；如组间需隔离，key 扩为三元组
- **Phase 2 线性扫描**：`find_node_in_tape` 是 O(n) 遍历；磁带内前缀 trie 可退化为 O(prefix_length)，当前规模（≤100 节点）不构成瓶颈
