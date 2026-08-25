# 运行时配置持久化设计（ControlState）

>本文档：设计"运行期控制面热改配置跨重启保留"的持久化方案。ControlState 保存组、策略、模式、候选集与治理；UpstreamService 使用独立私有 catalog 保存连接和凭据。剧本数据、遥测导出与静态 config.toml 的语义不在本文档范围内。

## 1. 背景与问题

控制面 API 支持运行期热改的配置全部驻留内存，进程重启后丢失：

| 状态 | 修改端点 | 当前存储 | 重启后果 |
|---|---|---|---|
| 默认组策略 | `PUT /internal/policy` | `policy_handle: RwLock<RuntimePolicy>`（main.rs） | 回落到 config.toml 默认值 |
| 服务组增删 | `POST/DELETE /internal/groups` | GroupControl 内存注册表（router / group_stores / candidates） | 运行期创建的组消失 |
| 组策略 | `PUT /internal/groups/{id}/policy` | `GroupEntry.policy: RwLock<RuntimePolicy>` | 回落到 config.toml |
| 组启用模式 | `PUT /internal/groups/{id}/modes` | `GroupEntry.enabled_modes: RwLock<BTreeMap>` | 回落到 config.toml |
| 组候选剧本集 | `PUT /internal/groups/{id}/scripts` | `candidates: RwLock<Vec<String>>` | 回落到 config.toml |
| 治理配置 | `PUT /internal/governance` | `Governance.cfg: RwLock<GovernanceConfig>` | 回落到 config.toml |
| Upstream catalog 与托管凭据 | `/internal/upstreams*` | `UpstreamService` 内部 catalog | forward / replay probe 无可解析连接 |
| 计费累计 token | 转发 / 回放时累加 | `billing.tokens: AtomicU64` | 清零 |

config.toml 的 `service_groups.<id>` 仅作为启动时的静态种子；运行期任何变更均不落盘。

## 2. 目标与非目标

### 目标
- 运行期控制面变更跨重启保留（组、策略、模式、候选集、治理、Upstream catalog）。
- config.toml 保持为用户维护的静态基线，程序不回写、不破坏其结构与注释。
- 写入原子、损坏容错；启动不因状态文件损坏而失败。
- 与现有架构一致：分层隔离、子模块配置自包含、复用既有原子写范式。

### 非目标
- 数据面状态持久化（剧本、轨迹、遥测）——已由 script_store / telemetry ndjson 承担。
- 高可用 / 多实例共享状态——控制面面向单实例。
- 计费 token 的精确持久化——见 §6.3。

## 3. 存储方式选型

**结论：单文件 JSON（全量快照）**。路径默认 `data/control-state.json`；文件为单个 JSON 根对象（结构见 §4）；进程启动时一次性读取进内存，任何控制面变更成功后整体重写该文件（tmp + rename 原子替换）。

| 候选 | 结论 | 理由 |
|---|---|---|
| **单文件 JSON** | ✅ 采用 | 数据规模为 KB 级（数个策略对象），写入频率为人工操作级（秒～分钟一次的 PUT），全量重写成本可忽略；配置契约均已实现 serde JSON 往返，直接序列化；人类可读、可 diff；tmp + rename 原子替换简单可靠（与 script_store 同范式） |
| JSONL | 不采用 | 追加流适合事件日志（遥测已用 ndjson）；配置是"键 → 最新值"的映射，JSONL 需读全量后按 key 合并最新行、删除需 tombstone，反而更复杂 |
| SQLite | 不采用 | 无结构化查询需求、无并发写者、无事务边界；引入原生依赖与编译复杂度，对 KB 级配置是过度设计 |
| TOML | 不采用 | 与 config.toml 风格一致是唯一优势；配置契约已有 serde JSON 支持，JSON 往返更直接，且避免与用户维护的 config.toml 格式混淆 |

边界说明：计费 token 是唯一的高频写入字段，与"每次变更整体重写"不兼容，处理方式见 §6.3（首版不落盘，或节流合并写）。

## 4. 数据模型

`ControlState` 为一个 JSON 根对象（serde 序列化，`format_version` 便于演进）：

```json
{
  "format_version": 1,
  "default_policy": {
    "mode": "replay",
    "seed": 42,
    "shaping": { "mode": "direct", "direct": { "ttft_ms": 50, "tpot_ms": 20 } },
    "fault": { "enabled": false }
  },
  "groups": {
    "g1": {
      "policy": { "mode": "replay", "seed": 7 },
      "mode_enable": { "replay": true, "record": true },
      "scripts": { "root": null, "candidates": ["s1", "s2"] }
    }
  },
  "governance": { "enabled": true, "rate_per_sec": 10, "burst": 20 },
  "billing_tokens": 123456
}
```

字段复用现有契约类型，不定义新结构：`default_policy` → `RuntimePolicy`；`groups.<id>` → `ServiceGroupConfig`；`governance` → `GovernanceConfig`；`billing_tokens` → u64（仅节流快照场景，见 §6.3）。

## 5. 模块落点与接线

### 5.1 新模块 `src/control/state/`

```
src/control/state/
├── mod.rs       # 声明与导出入口（mod + pub use，不含实现）
├── config.rs    # ControlStateConfig { state_file: PathBuf }，含默认值
├── store.rs     # StateStore：load / save（原子写：tmp + rename）
└── data.rs      # ControlState 结构、Default、从 AppConfig 提取种子
```

- `StateStore::load(path)`：文件不存在 → 返回 `ControlState::default()`；JSON 损坏 → 备份为 `*.corrupt.<unix_ts>`、记录告警日志并返回默认状态，启动不失败。
- `StateStore::save(&ControlState)`：写 `*.tmp` 后 `rename`，复用 script_store/file_store.rs 的既有范式。

### 5.2 配置接入

`ControlConfig` 增加 `state: ControlStateConfig`（`#[serde(default)]`），默认 `data/control-state.json`；`gen-config` 与 `--schema` 输出自动包含该配置项。

### 5.3 写路径收口

| 写操作 | 代码位置 | 持久化动作 |
|---|---|---|
| `put_policy`（默认组） | gateway/control/api.rs | `state.default_policy = policy` |
| `create_group` / `delete_group` | gateway/control/api.rs | `state.groups.insert / remove` |
| `put_group_policy` | gateway/control/api.rs | `state.groups[id].policy` |
| `put_group_modes` | gateway/control/api.rs | `state.groups[id].mode_enable` |
| `put_group_scripts`（候选集） | gateway/control/api.rs | `state.groups[id].scripts.candidates` |
| `put_governance` | gateway/control/api.rs | `state.governance` |
| Upstream 注册 / 修改 / 删除 / 默认切换 | upstream/service.rs | 独立原子保存 `data/upstreams.json` |
| 计费累加 | proxy/governance | 节流快照（§6.3） |

`ControlStateHandle` 与 `UpstreamService` 均由 `bootstrap/` 组合根创建并注入 `Gateway`。普通运行状态通过 `ControlStateHandle::update` 收口；Upstream 的探测、状态变更与持久化只能通过 `UpstreamService` 接口完成，Gateway handler 不接触 catalog 或凭据存储。

Upstream 写入遵循“先验证、后提交”：解析凭据 → 请求真实模型目录 → 校验默认模型 → 更新内存 catalog → tmp + rename 原子保存。托管凭据不进入 ControlState，也不通过读取 API 返回；Unix 下 catalog 文件权限为 `0600`。

### 5.4 启动恢复顺序（bootstrap）

1. 解析 config.toml（静态基线）。
2. `StateStore::load(state_file)` 得到 `state`。
3. state 为空（首启）：从 config.toml 提取默认组策略、`service_groups`、proxy.governance 组装 state 并立即保存，生成种子文件。
4. `UpstreamService` 加载 `data/upstreams.json`；catalog 不存在时，使用静态 Provider 配置作为候选并在真实模型探测成功后注册。
5. 按 `state.groups` 创建服务组，应用 `state.default_policy` 与 `state.governance`；Proxy 与 replay probe 注入同一个 UpstreamService。
6. 启动网关。

## 6. 关键设计决策

### 6.1 快照语义（state 为权威）

决策：state 文件存在时，运行期配置完全以 state 为准。

理由：运行期删除的组通过从 state 移除键而持久化，重启后不复活；语义单一，无 tombstone 机制。备选的覆盖语义（config 为底 + state 覆盖）需要 tombstone 记录已删除项，复杂度高且易错。

代价：config.toml 的 `service_groups` 仅在首次启动生效。该语义在文档与 `agent-cassette status` 输出中明示。

### 6.2 原子写与损坏容错

- 写：tmp + rename，避免半写文件。
- 读：JSON 解析失败 → 备份 `*.corrupt.<unix_ts>`、记录告警日志、以空 state 回落 config 种子，启动不失败。

### 6.3 计费 token 持久化：首版不落盘，节流快照为增量

计费为每请求高频累加，与"每次变更整体重写 JSON"不兼容。决策：首版 `billing_tokens` 不写入 state 文件（重启清零，文档注明为已知限制）。后续增量：billing 模块维护脏标记，由后台任务按阈值触发整体重写（每 30s 或累计 1000 token），`stop` 优雅退出前强制写一次。

### 6.4 state 文件路径：仅配置项

决策：`state_file` 仅作为 `control.state` 配置项，不增加 CLI 覆盖参数。状态文件路径属于部署拓扑，配置项已满足需求。

### 6.5 与其他持久化的边界

| 数据 | 归属 | 机制 |
|---|---|---|
| 剧本 / 节点 | script_store | `data/scripts/` 文件 |
| 遥测事件 | telemetry | `data/telemetry.ndjson` |
| 运行期配置 | ControlState（本文档） | `data/control-state.json` |
| Upstream catalog / 托管凭据 | UpstreamService | `data/upstreams.json`（原子写；Unix 0600） |
| 静态基线 | config.toml | 用户维护，程序只读 |

## 7. 验收标准（容器级 e2e，禁止 Mock）

1. 创建组并修改其策略 / 模式 / 候选集，修改默认组策略与治理配置 → 重启进程 → 全部保留。
2. 删除组 → 重启 → 组不复活。
3. 首启无 state 文件 → 生成种子文件，组来自 config.toml。
4. 手工损坏 state 文件 → 启动成功，坏文件被备份，回落 config 种子。
5. `put_governance` 后 state 文件内容与 API 返回值一致（往返校验）。
