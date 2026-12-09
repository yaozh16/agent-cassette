# 运行时配置持久化设计（ControlState）

<!--
描述控制面配置的存储契约、启动恢复与写入行为。
-->

## 1. 数据职责

`ControlState` 保存默认组策略与接入开关、服务组配置和治理配置。`UpstreamService` 独立保存连接、模型目录和凭据。

| 数据 | 管理模块 | 存储 |
|---|---|---|
| 默认组策略与接入开关、服务组、候选剧本集、治理配置 | `control/state` | `data/control-state.json` |
| Upstream catalog 与托管凭据 | `upstream` | `data/upstreams.json`，Unix 权限 `0600` |
| 剧本与节点 | `script_store` | `data/scripts/` |
| 遥测事件 | `telemetry` | 配置指定的导出文件 |
| 计费累计 token | `proxy/governance` | 进程内计数，重启清零 |
| 静态配置 | 用户 | `config.toml`，程序只读 |

控制面持久化面向单实例。各实例分别使用自己的运行目录和状态文件。

## 2. 快照契约

状态文件是完整的 JSON 快照，字段复用对应模块的契约类型。

| 字段 | 类型 | 含义 |
|---|---|---|
| `format_version` | `u32` | 存储格式版本 |
| `default_policy` | `Option<RuntimePolicy>` | 默认组的运行策略 |
| `default_mode_enable` | `Option<ModeEnable>` | 默认组开放的接入方式 |
| `groups` | `HashMap<String, ServiceGroupConfig>` | 服务组策略、启用模式和候选剧本集 |
| `governance` | `Option<GovernanceConfig>` | 限流与计费配置 |

Upstream 凭据和计费累计值不进入此快照。删除服务组时移除 `groups` 中对应的键，重启恢复时不会从静态配置重新创建该组。

## 3. 模块与接口

```text
src/control/state/
├── mod.rs       # 声明与导出
├── config.rs    # 状态文件路径与默认值
├── data.rs      # ControlState 与静态配置种子
└── store.rs     # StateStore 与 ControlStateHandle
```

| 接口 | 输入 | 输出与行为 |
|---|---|---|
| `StateStore::new` | 状态文件路径 | 存储句柄 |
| `StateStore::load` | 无 | 读取 `ControlState`，或返回读取错误 |
| `StateStore::save` | `&ControlState` | 写入完整快照，返回保存结果 |
| `ControlStateHandle::snapshot` | 无 | 内存快照 |
| `ControlStateHandle::update` | 修改快照的闭包 | 更新内存并保存，返回执行结果 |

`ControlConfig` 嵌入 `ControlStateConfig`。路径配置为 `control.state.state_file`，默认 `data/control-state.json`，相对路径由运行目录解析。

`bootstrap` 创建存储句柄并注入网关。控制面通过 `ControlStateHandle` 保存配置，通过 `UpstreamService` 管理上游连接。

## 4. 启动恢复

1. 读取静态配置并解析运行目录。
2. 加载状态文件。文件不存在时返回空快照。JSON 损坏时备份为 `*.corrupt.<unix_ts>`，记录日志并返回空快照。其他读取错误向调用方返回。
3. 快照为空时，从静态配置组装默认组策略与接入开关、服务组和治理配置。状态文件不存在时写入种子快照。
4. 根据快照恢复默认组策略与接入开关、服务组和治理配置。
5. 加载独立的 Upstream catalog。catalog 不存在时，对静态 Provider 候选执行凭据解析、模型目录探测和默认模型校验，成功后注册。
6. 将策略、存储、Upstream 和各数据面接口装配到网关。

有效的运行快照决定控制面配置。静态配置提供空快照的启动种子；快照未包含默认组接入开关时，使用静态配置的 `gateway.router.mode_enable`。

## 5. 写入行为

| 控制操作 | 快照字段 |
|---|---|
| 修改默认组策略 | `default_policy` |
| 创建、删除服务组 | `groups` |
| 修改组策略 | `groups[id].policy` |
| 修改默认组接入开关 | `default_mode_enable` |
| 修改组启用模式 | `groups[id].mode_enable` |
| 修改组候选剧本集 | `groups[id].scripts.candidates` |
| 修改治理配置 | `governance` |

控制操作更新运行配置后，经 `ControlStateHandle::update` 保存完整快照。存储先写同目录的临时文件，再通过 `rename` 替换状态文件。

保存失败时，调用方收到错误，内存配置可能已经更新。该操作不提供内存与磁盘之间的事务回滚。

Upstream 的注册和替换先验证连接与模型，再保存独立 catalog。读取 API 不返回托管凭据。
