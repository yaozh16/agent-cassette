# 回放锁带：游标按序匹配设计

> 状态：已实现。6 个 e2e 全绿，全量 60 过 / 4 存量环境失败，零回归。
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

**根源**：把"选带"和"走带"两个问题都压给了内容寻址。"选带"适合内容
寻址（一次决策），"走带"适合顺序消费（N 次执行）。

## 2. 方案：锁带 + 三级匹配路径

```
请求到达 (URL 含 /sessions/{tape}/{instance}/)
                            │
                            ▼
              ┌──────────────────────────┐
              │ ① 游标快路径  O(1)        │
              │   请求.sig == 节点[P]?   │
              │     是 → 返回节点[P]      │
              │         游标 → P+1        │
              └──────────┬───────────────┘
                         │ 否
                         ▼
              ┌──────────────────────────┐
              │ ② 重试路径                │
              │   请求.sig == 节点[P-1]? │
              │     是 → 返回节点[P-1]    │
              │         游标不动（幂等）   │
              └──────────┬───────────────┘
                         │ 否
                         ▼
              ┌──────────────────────────┐
              │ ③ 带内重同步              │
              │   在锁定磁带内做          │
              │   内容寻址（最长前缀）     │
              │   找到 Q → 返回节点[Q]    │
              │           游标 → Q+1      │
              └──────────┬───────────────┘
                         │ 全 miss
                         ▼
              ┌──────────────────────────┐
              │ ④ fallback               │
              │   error / forward        │
              │   + 遥测 tier=miss       │
              └──────────────────────────┘
```

**为什么 ③ 能救异步交错**：前缀结构天然区分会话流。subagent A 的第 2
轮请求以 A 的第 1 轮为前缀，不包含父会话的轮次——trie 上本来就是不同的
链。交错到达时每次 ③ 重同步都能找对链上的下一个节点。

## 3. 身份与并发

| 问题 | 解法 |
|---|---|
| 请求本身**没有** agent 标识 | runner 通过 URL 注入：`baseURL = http://gw:8080/mode/replay/sessions/{tape}/{instance}/v1` |
| 50 并发 agent 回同一磁带 | 各自 instance_id → 各自游标 → 互不踩 |
| subagent 与 parent 请求 | 共用 URL 身份（同一游标），靠 ③ 重同步各走各的链（内容前缀天然区分） |
| 没有 URL 身份时（`/mode/replay/v1`） | 降级到现有全局内容匹配（无状态幂等，并发安全，不抗漂移） |

游标模式是 **opt-in**：runner 想要精确走带就分配身份，想要简单压测就用
原有路径。

## 4. Subagent 异步场景

| 场景 | 磁带内形态 | 匹配行为 |
|---|---|---|
| 串行 subagent（spawn 后等） | 连续块：P1 P2 A1 A2 A3 P3 | ①按序完美工作，零 resync |
| 并行异步 subagent | 交错序：P1 A1 B1 P2 A2 B2 | ③重同步：每次交错触发内容搜索，结果正确，③ 频率即调度不确定性遥测 |
| subagent 独立 session | 各自独立磁带 | 各走各的，无问题 |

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

新增 `locked_sessions: RwLock<HashMap<String, LockedSession>>`，key =
`{tape_id}/{instance_id}`，值含 `cursor: usize` 与 `last_access_us: u64`
（TTL 驱逐：超 10000 条会话时清理 10 分钟未活跃条目）。

`stream()` 在 `replay_lock` 存在时走 `locked_match()`（三级匹配），否则
走原有全局内容匹配（零改动）。找到节点后统一走 `serve_matched_node()`
（hook → 整形 → 故障注入 → 流构建，原有逻辑不变）。

### 遥测

锁带模式的 `replay.match` 事件新增字段：

```json
{
  "mode": "locked",
  "tier": "cursor" | "retry" | "resync" | "miss",
  "script": "<tape_id>",
  "node": <node_idx>,
  "cursor_before": <int>,
  "cursor_after": <int>
}
```

tier 分布 = 调度确定性的直接度量：
- 全 cursor：完全确定（理想态）
- 少量 resync：有调度不确定性，但回放正确
- 大量 resync：高度异步，考虑是否该分 session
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

## 7. 已知边界

- **磁带耗尽**：游标 > node_count 时 ③ 搜索不到 → miss → fallback（比
  现有"静默最长前缀降级"更诚实）
- **同 key 多次消费**：当前 ③ 重同步取最长前缀首个命中（未做显式 FIFO
  消费标记）；如需严格 FIFO，后续在 LockedSession 加已消费位图
- **跨组隔离**：游标 key 未含 group（当前同一 (tape, instance) 在不同组
  间共享游标）；如组间需隔离，key 扩为三元组
