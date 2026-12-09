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

## 页面与操作

首页为服务组目录。点击组 ID 进入工作空间，使用“概览与接入、运行配置、剧本集、观测”定位内容。准备录制和接入回放使用当前组的端点。

| 任务 | 入口 |
|---|---|
| 创建和选择组 | `/groups` |
| 配置指定组 | `/groups/<group>/config` |
| 选择回放候选 | `/groups/<group>/scripts` |
| 准备录制 | `/groups/<group>/record` |
| 接入回放 | `/groups/<group>/replay` |
| 全局剧本库 | `/scripts` |
| 上游连接 | `/upstreams` |
| 会话和事件 | `/observe` |
| 全局治理 | `/settings/governance` |
| 进程用量 | `/settings/usage` |
| 采集偏好 | `/settings/capture` |
| 定时校准 | `/settings/diagnostics` |
| 使用帮助 | `/help/` |

### 配置服务组

在目录创建组，系统复制当前全局剧本集。进入运行配置修改策略与启用模式，分别保存。运行策略通过分区按钮切换，分区共享完整草稿，“保存策略”提交所有策略分区。

剧本集可选择全部组内剧本或指定候选。指定候选时至少选择一个剧本。默认组使用全部全局剧本，需要指定候选时创建独立服务组。默认组模式开关是当前进程设置，持久启动值由核心配置提供。

点击组内剧本进入只读副本详情。全局资产与组内副本可能不同，编辑全局资产不会自动覆盖已有副本。

### 录制与回放

准备录制时填写目标 session ID。Hook 计划按目标 ID 共享，独立发布。生成的命令用于在核心服务所在主机执行，不自动启动 Agent。模式未启用时先到运行配置启用。

剧本详情的“用于回放”要求选择已有同名副本的独立组。确认后将候选范围设置为该副本，再进入接入页。“继续录制”携带目标 ID 进入指定组的准备页面。

### 浏览资产与连接

全局剧本库支持导入、导出、删除和 JSON 编辑。保存使用 ETag，陈旧编辑被拒绝。详情默认显示请求映射，元数据通过标签查看。

上游连接目录提供注册、测试、设为默认、编辑和删除。编辑直接进入连接地址。托管凭据留空表示保留现有 Key，API 不返回明文。

### 查看结果

运行观测合并持久资产来源 session 与近期事件。组关联来自近期事件，事件窗口仅含当前进程最近 1024 条。空结果不代表从未运行。

会话详情包含关联资产画像、请求与事件、录制行为捕获。画像来自资产，不受事件筛选限制。多个关联资产需要选择查看对象。AcTrail 手动捕获写入当前选择的资产，全局同步偏好在采集设置中修改。

## 帮助与构建

点击侧栏“使用帮助”打开静态手册，帮助页可返回控制台。文档读取不依赖核心服务。

<!-- 帮助正文维护在 docs/manual，Vite 转换链接文档并输出 web/dist/help。 -->

修改文档或前端后重新运行 `cargo build --release -p agent-cassette-web`。发布时携带 Web 二进制和整个 `web/dist`。开发服务同样提供 `/help/`。

## 端到端验证

在已构建真实核心和 Web 服务的环境中执行：

```bash
npm --prefix web/ui exec playwright install chromium
npm --prefix web/ui run test:e2e
```

测试自行启动真实进程并隔离操作目录。可用 `PLAYWRIGHT_CHROMIUM_EXECUTABLE` 指定本机 Chromium 路径。上游连通和 AcTrail 捕获需要配置真实外部服务。
