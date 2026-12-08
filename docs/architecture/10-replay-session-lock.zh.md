# 回放锁带：per-chain 游标按序匹配设计

<!--
描述锁带回放的请求身份、链内匹配、耗尽处理与生命周期。
-->

## 1. 入口与身份

锁带端点使用默认组，固定磁带，并为每个实例维护回放进度：

```http
POST /mode/replay/sessions/{tape_id}/{instance_id}/v1/chat/completions
DELETE /internal/replay/sessions/{tape_id}/{instance_id}
```

普通 `/mode/replay/v1/chat/completions` 端点按请求内容在候选剧本中匹配。锁带端点只在指定磁带内匹配。

| 身份信息 | 会话键 |
|---|---|
| 有客户端连接 IP | `{tape_id}/{instance_id}#{client_ip}` |
| 无客户端连接 IP | `{tape_id}/{instance_id}` |

同一会话内的父 Agent 和子 Agent 共享磁带，各条对话链分别维护进度。多个 Agent 共用客户端 IP 时，调用方使用不同的 `instance_id` 隔离它们。

## 2. 链与游标

`LockedSession` 持有一组 `ChainPosition`：

```rust
struct ChainPosition {
    last_matched: usize,
    next: usize,
}
```

`last_matched` 是该链最近命中的节点，`next` 是下一个待匹配节点。链内导航按匹配键的前缀延续关系寻找后继，跳过其他链交错写入的节点。

同一会话的匹配与游标更新在写锁内完成，响应流在匹配完成后执行。

## 3. 匹配顺序

| 步骤 | 条件 | 行为 |
|---|---|---|
| 严格链归属 | 请求符合最近命中节点的链归属条件 | 依次尝试游标匹配、同请求重试、顺序推进 |
| 链根归属 | 严格归属失败，但请求符合该链根的前缀 | 游标有效时直接返回下一个节点，标记 `sequential` |
| 带内重同步 | 所有链均未返回节点 | 在指定磁带内按内容匹配节点 |
| 链分配 | 重同步找到节点 | 更新该节点所属链，或创建一条链 |
| 未命中 | 带内无匹配，或触发耗尽保护 | 按 `fallback.on_miss` 返回错误或真实转发 |

严格链归属后的处理顺序为：

1. 请求匹配 `next` 节点时返回该节点，推进游标，标记 `cursor`。
2. 请求内容与 `last_matched` 的键完全相同时返回该节点，游标不动，标记 `retry`。
3. 前缀键链的游标有效时返回 `next`，推进游标，标记 `sequential`。

Exact 和 Structured 键不使用顺序推进来接收未命中请求。它们按内容匹配规则处理。

命中节点后，响应统一经过 Hook、整形、故障注入和流构建。

## 4. 耗尽与释放

链耗尽后，带内重同步不能将节点重新归入已经走完的链，也不能从已经走完的链根创建新链。这两种情况返回 `miss`。同请求重试仍按 `retry` 规则处理。

未命中交给回退接口，原因标记为 `locked_miss`。`on_miss=error` 返回错误，`on_miss=forward` 且转发接口可用时发送真实请求。

调用方复用同一实例开始独立回放前，通过 DELETE 端点释放进度。释放会同时移除该磁带和实例的裸键，以及所有客户端 IP 对应的键。重复释放返回 `released=false`。

会话总数超过 10,000 时，匹配入口清理超过 10 分钟未访问的会话。进程重启清空所有内存游标。

## 5. 遥测

命中节点时输出 `replay.match`：

| 字段 | 含义 |
|---|---|
| `mode` | `locked` |
| `tier` | `cursor`、`retry`、`sequential` 或 `resync` |
| `script`、`node` | 磁带和节点 |
| `chain_root` | 对话链根节点 |
| `cursor_before`、`cursor_after` | 匹配前后的游标记录 |
| `cursor_key` | 含客户端 IP 的会话键，无 IP 时使用裸键 |

未命中进入回退处理。执行真实转发时，`replay.fallback` 携带 `reason=locked_miss`。

## 6. 匹配约束

- 每个会话最多保存 16 条链位置，超过时移除最早加入的位置。
- 多条链共享同一根且请求内容发生漂移时，链根归属按链位置顺序选择。
- 带内重同步按内容搜索，不提供同键重复请求的 FIFO 消费保证。
- 带内内容搜索为线性扫描，磁带大小影响未命中和重同步开销。
- 进度属于内存会话，实例释放、过期清理和进程重启都会使其重新开始。
