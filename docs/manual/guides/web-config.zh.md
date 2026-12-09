# 使用 Web 界面配置

管理控制台（`agent-cassette-web`）的配置表单由后端 JSON Schema 动态渲染：后端新增配置字段会自动出现在界面中，前端无需改代码。

## 第一步：启动控制台

本地需要 Node.js、npm 和前端依赖。首次准备前端依赖时，在项目根目录执行：

```bash
npm --prefix web/ui ci
```

构建 Web 服务和静态资源：

```bash
cargo build --release -p agent-cassette-web
```

随后分别启动核心服务与控制台：

```bash
./target/release/agent-cassette -c config.toml
AGENT_CASSETTE_WEB_DIST=web/dist ./target/release/agent-cassette-web
```

浏览器打开 `http://127.0.0.1:8081`，进入管理控制台。

核心服务与 Web 应以同一系统用户启动。Web 通过本机服务注册自动发现核心 API 地址，同一发现目录下需要有且仅有一个运行中的核心服务。

Web 默认监听 `127.0.0.1:8081`。使用 `--listen` 或 `AGENT_CASSETTE_WEB_ADDR` 设置 Web 监听地址，命令行参数优先。该地址与核心 API 地址分别配置，两者的监听端口不能冲突。例如，让其它机器访问 Web 的 2095 端口：

```bash
./target/release/agent-cassette-web --listen 0.0.0.0:2095
```

浏览器打开 `http://服务器IP:2095`。启动日志中的 `web ui listening` 显示 Web 地址。

## 页面地址与使用帮助

控制台的各个页面有独立 URL，支持直接访问、刷新和浏览器前进后退。

| 页面 | 地址 |
|---|---|
| 服务组总览 | `/overview` |
| Upstream 管理 | `/upstreams` |
| 剧本管理 | `/scripts` |
| 剧本详情 | `/scripts/<id>` |
| 磁带画像 | `/profile?session=<id>` |
| 遥测 | `/telemetry` |
| 治理与计费 | `/governance` |
| 使用帮助 | `/help/` |

点击侧栏的 **使用帮助** 打开使用手册。每篇帮助文档都有独立 HTML 地址，可以收藏或分享。帮助页顶部可返回控制台，侧边目录可跳转到本页章节。读取帮助不需要核心服务运行。

<!-- 帮助构建契约：正文只维护在 docs/manual/。Vite 从手册首页递归转换引用的 Markdown，复制引用资源，并输出到 web/dist/help/。 -->

在前端依赖已安装的环境中，运行以下命令即可构建 Web 服务，并自动将帮助页面与控制台生成到 `web/dist`：

```bash
cargo build --release -p agent-cassette-web
```

修改 Markdown 后再次执行该命令，Cargo 会自动重新生成静态帮助。构建脚本使用本地 Node.js、npm 和前端依赖，不安装或下载依赖。发布时携带 Web 二进制和整个 `web/dist` 目录。`npm run dev` 也提供 `/help/` 预览。

## Upstream 管理标签

该标签管理 forward 与 replay probe 共用的真实 MaaS 连接：

1. 填写连接 id、协议类型、Base URL、默认模型和凭据来源；
2. 点击 **校验并注册**，后端会携带真实凭据读取模型目录；只有默认模型确实存在时才注册成功；
3. 已注册连接可编辑、删除、设为默认，或点击 **测试连接** 重新读取模型目录并查看耗时；
4. 展开“模型目录”可查看该连接注册时发现的全部模型。

环境变量凭据只保存变量名；托管 API Key 是只写字段，列表和编辑接口都不会向浏览器返回明文。编辑托管凭据时留空表示保留现有 Key。

## 服务组总览标签

页面顶部表格列出全部服务组（含默认组），显示 `id`、启用模式、剧本数与当前模式。

**创建服务组**：在表格下方的“组 id（留空自动生成）”输入框填写 id（如 `demo`）→ 点击 **创建服务组** 按钮。新组会自动复制全局剧本集，并出现在表格中。

## 剧本 / Sessions 标签

列表展示剧本 id（即录制 session）、版本、节点数、创建时间、model、provider 与最新磁盘版本健康状态。页面会合并常规剧本列表和 `/internal/scripts/health` 扫描结果，因此 meta 或节点文件损坏、无法出现在常规列表中的目录仍会以“损坏”状态展示并给出原因。

健康剧本可以查看、导出和编辑 JSON；保存携带 ETag 做并发条件写。缺失或损坏剧本禁用查看/导出与编辑入口，但仍可删除后重新录制或导入。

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

- **页面没有配置项 / 空白**：确认核心服务已启动且 Web 日志未报告核心服务自动发现失败；同一用户下同时启动多个核心服务时，Web 会拒绝猜测目标。
- **改了后端配置结构，界面没变化**：刷新浏览器重新拉取 schema 即可，前端无需改动。
- **保存报错**：后端按 schema 解析并校验，错误信息含字段路径，按提示修正后重新保存。

## 附录：涉及 REST API 索引

| 方法 | 路径 | 用途 | 对应界面操作 |
|---|---|---|---|
| GET | `/internal/schema` | 拉取配置 root schema（动态表单数据源） | 控制台启动时自动获取 |
| GET/POST | `/internal/upstreams` | 查看 / 注册真实上游连接 | Upstream 管理 → 列表 / 校验并注册 |
| PUT/DELETE | `/internal/upstreams/{id}` | 校验后更新 / 删除连接 | Upstream 管理 → 编辑 / 删除 |
| PUT | `/internal/upstreams/{id}/default` | 设置默认连接 | Upstream 管理 → 设为默认 |
| POST | `/internal/upstreams/{id}/test` | 真实读取模型目录并计时 | Upstream 管理 → 测试连接 |
| GET | `/internal/policy` | 查看默认组策略 | 默认组策略表单初始值 |
| PUT | `/internal/policy` | 全量更新默认组策略 | 默认组策略 → 保存策略 |
| GET | `/internal/groups` | 服务组列表 | 服务组总览表格 |
| POST | `/internal/groups` | 创建服务组 | 服务组总览 → 创建服务组 |
| GET | `/internal/scripts` | 健康剧本元数据列表 | 剧本 / Sessions → 列表元数据 |
| GET | `/internal/scripts/health` | 全目录健康扫描 | 剧本 / Sessions → 健康状态与损坏项 |
| GET/PUT | `/internal/scripts/{id}` | 查看 / 条件编辑健康剧本 | 剧本 / Sessions → 查看 / 编辑 JSON |
| GET/PUT | `/internal/groups/{group}/policy` | 组级策略查看 / 热更新 | 服务组配置 → 保存策略 |
| PUT | `/internal/groups/{group}/modes` | 更新组启用模式 | 服务组配置 → 保存模式 |
| GET/PUT | `/internal/groups/{group}/scripts` | 候选剧本查看 / 设置 | 服务组配置 → 保存候选集 |
| DELETE | `/internal/groups/{group}` | 删除服务组 | 服务组配置 → 删除服务组 |
| GET/PUT | `/internal/governance` | 治理参数查看 / 热更新 | 治理与计费 → 保存治理 |
| GET | `/internal/billing` | 计费累计与治理配置 | 治理与计费 → 累计计费 token |
| GET | `/internal/calibration` | 定时精度自校准 | 校准与遥测 → 运行自校准 |
| GET | `/internal/telemetry?limit=N` | 最近遥测事件 | 校准与遥测 → 读取最近遥测 |
