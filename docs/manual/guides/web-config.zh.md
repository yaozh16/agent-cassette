# 使用 Web 界面配置

管理控制台（`agent-cassette-web`）的配置表单由后端 JSON Schema 动态渲染：后端新增配置字段会自动出现在界面中，前端无需改代码。

## 第一步：启动控制台

在项目根目录执行（首次需先构建前端与 BFF）：

```bash
cd web/ui && npm ci && npm run build
cd ../.. && cargo build --release -p agent-cassette-web
```

随后分别启动核心服务与控制台：

```bash
./target/release/agent-cassette config.toml
AGENT_CASSETTE_API=http://127.0.0.1:8080 AGENT_CASSETTE_WEB_DIST=web/dist \
  ./target/release/agent-cassette-web
```

浏览器打开 `http://127.0.0.1:8081`，进入管理控制台。

## 服务组总览标签

页面顶部表格列出全部服务组（含默认组），显示 `id`、启用模式、剧本数与当前模式。

**创建服务组**：在表格下方的“组 id（留空自动生成）”输入框填写 id（如 `demo`）→ 点击 **创建服务组** 按钮。新组会自动复制全局剧本集，并出现在表格中。

## 剧本 / Sessions 标签

只读列表，展示剧本 id（即录制 session）、版本、节点数、创建时间、model 与 provider。录制后刷新页面即可看到新剧本。

## 默认组策略标签

该分区是 schema 驱动的**策略表单**，所有字段来自 `GET /internal/schema` 的 `#/$defs/RuntimePolicy`：

- 顶部“模式”下拉框：切换 `forward` / `replay` / `replay-proxy` / `mixed`；
- 嵌套配置（整形、故障、探针等）以**可折叠分区**展示，点击分区标题展开后编辑子字段；
- 枚举字段（如整形档位、探针模式）为下拉框；数值字段为数字输入框；开关字段为复选框；
- 未修改的字段显示默认值占位，保存时自动回落后端默认；
- 修改完成后点击 **保存策略** 按钮，立即热更新、不断流。

> 探针（replay-proxy）配置在“Probe”折叠分区内：`Mode`（sync 门控 / async 仅测量）、`Sync Tail`、`Max Tokens`、`Strip Tools`、`Timeout Ms`、`On Error`、`Max Concurrency`。

## 服务组配置标签

在顶部下拉框选择要操作的服务组（默认显示“选择服务组…”），下方出现四块内容：

1. **策略**：与默认组相同的 schema 驱动表单，修改后点击 **保存策略**，只影响该组；
2. **启用模式**：在模式复选框组中勾选该组可访问的模式（未勾选即禁用）→ 点击 **保存模式**；
3. **候选剧本**：在输入框按逗号填写剧本 id（留空 = 全部可用）→ 点击 **保存候选集**；
4. **组内剧本**：表格展示该组实际加载的剧本；页面底部有 **删除服务组** 按钮（删除不影响全局剧本）。

## 治理与计费标签

表单字段由 `#/$defs/GovernanceConfig` 驱动：

- 勾选“启用限流”开关；
- 填写“速率 (req/s)”与“突发容量”；
- 点击 **保存治理** 按钮立即生效；
- 下方展示累计计费 token。

## 校准与遥测标签

- 点击 **运行自校准** 按钮，等待片刻后显示定时误差报告（samples / mean / p99 / max）；
- 点击 **读取最近遥测** 按钮，下方按行展示最近遥测事件 JSON。

## 常见问题

- **页面没有配置项 / 空白**：确认核心服务已启动且 `http://127.0.0.1:8080/internal/schema` 可访问（控制台默认代理到该地址，可用 `AGENT_CASSETTE_API` 修改后重启 BFF）。
- **改了后端配置结构，界面没变化**：刷新浏览器重新拉取 schema 即可，前端无需改动。
- **保存报错**：后端按 schema 解析并校验，错误信息含字段路径，按提示修正后重新保存。

## 附录：涉及 REST API 索引

| 方法 | 路径 | 用途 | 对应界面操作 |
|---|---|---|---|
| GET | `/internal/schema` | 拉取配置 root schema（动态表单数据源） | 控制台启动时自动获取 |
| GET | `/internal/policy` | 查看默认组策略 | 默认组策略表单初始值 |
| PUT | `/internal/policy` | 全量更新默认组策略 | 默认组策略 → 保存策略 |
| GET | `/internal/groups` | 服务组列表 | 服务组总览表格 |
| POST | `/internal/groups` | 创建服务组 | 服务组总览 → 创建服务组 |
| GET/PUT | `/internal/groups/{group}/policy` | 组级策略查看 / 热更新 | 服务组配置 → 保存策略 |
| PUT | `/internal/groups/{group}/modes` | 更新组启用模式 | 服务组配置 → 保存模式 |
| GET/PUT | `/internal/groups/{group}/scripts` | 候选剧本查看 / 设置 | 服务组配置 → 保存候选集 |
| DELETE | `/internal/groups/{group}` | 删除服务组 | 服务组配置 → 删除服务组 |
| GET/PUT | `/internal/governance` | 治理参数查看 / 热更新 | 治理与计费 → 保存治理 |
| GET | `/internal/billing` | 计费累计与治理配置 | 治理与计费 → 累计计费 token |
| GET | `/internal/calibration` | 定时精度自校准 | 校准与遥测 → 运行自校准 |
| GET | `/internal/telemetry?limit=N` | 最近遥测事件 | 校准与遥测 → 读取最近遥测 |
