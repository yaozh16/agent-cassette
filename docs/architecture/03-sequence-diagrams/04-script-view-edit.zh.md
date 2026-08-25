# 剧本查看与编辑（Script View / Edit with Validation）时序图

> 本文档：用序列图说明 web 前端查看 / 编辑剧本的功能设计——现状只读、目标查看编辑流程与一致性校验 / 健康检查决策，用于对齐 control/script 校验端口与 web UI 剧本管理视图。
> 图中调用均为伪代码，仅表达接口语义（如 `GET /internal/scripts/{id}`、`validate(script)`），不代表真实函数签名。

## ① 现状：web 只读元数据，改文件需重启

```mermaid
sequenceDiagram
    autonumber
    participant User as 剧本工程师
    participant Web as Web UI
    participant Gw as 控制面 API

    User->>Web: 打开"剧本 / Sessions"
    Web->>Gw: GET /internal/scripts
    Gw-->>Web: ScriptMeta 列表（id / 版本 / 节点数）
    Web-->>User: 只读表格（无法查看内容 / 修改）

    Note over User,Gw: 修改剧本只能手工改 meta/nodes 文件并重启服务（启动重建索引）
```

## ② 目标：查看 / 编辑 + 一致性校验

```mermaid
sequenceDiagram
    autonumber
    participant User as 剧本工程师
    participant Web as Web UI
    participant Gw as 控制面 API
    participant Ctrl as ScriptControl
    participant Store as ScriptStore
    participant Replay as 回放引擎

    User->>Web: 点击某剧本"查看 / 编辑"
    Web->>Gw: GET /internal/scripts/{id}
    Gw->>Ctrl: health + get_script
    Ctrl->>Store: get_script_strict（严格读取）
    Store-->>Ctrl: {status: ok, script}
    Ctrl-->>Gw: 内容 + 状态
    Gw-->>Web: 完整 Script + ETag(revision)
    Web-->>User: 格式化 JSON 视图 / 编辑框

    User->>Web: 修改内容 → 保存
    Web->>Gw: PUT /internal/scripts/{id}（If-Match + 新内容）
    Gw->>Ctrl: update_script（校验 → 写入）
    Ctrl->>Ctrl: validate(script)：id / version / node_count / match_key / weight
    Ctrl->>Store: replace_script(expected_revision)
    Ctrl->>Store: get_script_strict 重读确认可加载
    Store-->>Ctrl: ok / revision 冲突（412）
    Ctrl->>Replay: on_script_updated（刷新缓存）
    Replay-->>Ctrl: accepted
    Ctrl-->>Gw: ok（校验失败 → 422 字段错误）
    Gw-->>Web: 204 / 422
    Web-->>User: 保存成功 / 错误提示

    Note over Store,Replay: revision 变化 → 回放索引自动重建，无需重启
```

## ③ 决策细节

```mermaid
flowchart TD
    A["GET /internal/scripts/{id}"] --> B{"健康检查"}
    B -->|"缺失（meta 不存在）"| C["status=missing → 404"]
    B -->|"损毁（meta 不可解析 / 节点行坏 / node_count 不一致）"| D["status=corrupted → 只读展示 + 详情"]
    B -->|"正常"| E["status=ok → 返回完整剧本 JSON"]
    E --> F["用户在 UI 编辑 JSON"]
    F --> G{"PUT 前置：当前状态?"}
    G -->|"missing / corrupted"| H["409 拒绝修改（不允许修改）"]
    G -->|"ok 且 If-Match 缺失"| P["428 要求携带 revision"]
    G -->|"ok 且 If-Match 有效"| I["validate(script)"]
    I -->|"失败"| J["422 字段级错误（不改动仓库）"]
    I -->|"通过"| K["replace_script 条件写入（per-id 写锁）+ bump revision"]
    K --> L["get_script_strict 重读确认"]
    L -->|"失败"| M["500（写后不可加载，异常保留）"]
    L -->|"成功"| R["通知 ScriptUpdateSink 刷新回放缓存"]
    R --> N["204 + telemetry script_updated"]
    N --> O["回放索引自动重建（无需重启）"]
```

关键语义：

- 编辑对象：全局（master）剧本最新版本，**就地更新不换版本**（与录制合并语义一致）；版本不可由编辑修改；
- 一致性校验（`control/script/validate.rs`）：`id` 合法且 **body.meta.id 必须与路径 id 一致**、`version` 等于仓库当前最新、`meta.node_count == nodes.len()`、`nodes` 非空、每个节点 `match_key` 有效且值非空（exact/prefix 非空，structured 至少一个字段）、`weight > 0`；
- 健康检查（`script_store` 严格读取）：meta 不可解析、节点行解析失败、`node_count` 与节点数不一致、节点为空 → 判定 `corrupted`；meta 不存在 → `missing`；两类状态**均禁止修改**（PUT 返回 404 / 409）；
- 可发现性：列表接口只暴露健康 meta，损坏/缺失剧本需经 `GET /internal/scripts/health`（目录级扫描，含 meta 不可解析 / 节点行损坏 / node_count 不一致）暴露，UI 才能看到并禁止修改；
- 并发安全：录制通过 `merge_script_live` 在仓库层 per-id 锁内完成“读当前值 → 合并 → 写回”，编辑通过同一把锁执行条件替换，meta 内持久 revision 随每次写入递增，Web 通过 ETag / If-Match 拒绝陈旧编辑，避免"编辑 write_meta/write_nodes 整写"与"录制 append_nodes 追加"交错丢节点；组内录制同步回全局的写入同样走该锁；
- 写后重读确认可加载，保证"修改后还能加载"；写入走 `replace_script`（per-id 锁内校验 revision + 原子 rename + bump revision），重读成功后通过 `ScriptUpdateSink` 更新缓存，回放索引下次请求自动重建，无需重启；
- 打点：成功编辑发射 `script_updated`（script_id / version / nodes / source=web_edit）；
- 边界：v1 仅支持全局剧本编辑，组内副本不同步（组创建时复制全局，录制同步回全局机制不变）。
