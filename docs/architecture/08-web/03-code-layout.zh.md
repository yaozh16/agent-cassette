# Web UI 代码布局

Web UI 采用应用、页面、领域组件、基础控件、样式和数据工具六层。目录结构表达依赖方向，具体页面不能反向导入应用层。

- `web/build.rs`
  - 监听文档、引用资源和前端源码，调用本地 npm 构建控制台与静态帮助
- `web/ui/`
  - `index.html`
    - HTML 入口和页面元信息
  - `help/`
    - `plugin.js`
      - Vite 构建与开发服务的静态帮助入口
    - `site.js`
      - 从使用手册生成 HTML，转换本地链接、标题锚点并收集引用资源
    - `style.css`
      - 工作区帮助正文与目录的隔离样式，区分标题层级、正文和可点击链接
  - `src/`
    - `main.jsx`
      - React 挂载入口
      - 引入全局样式入口
    - `App.jsx`
      - URL 路由与页面选择
      - schema 初始化
      - 页面错误状态与磁带画像查询参数
      - 组装 `AppShell`
    - `api.js`
      - 控制面请求
      - 下载与时间格式化工具
    - `schema.js`
      - schema 解析与字段名称格式化
    - `pages/`
      - `help/Help.jsx`：在工作区同步读取构建生成的文档、显示路径导航、处理内部链接与章节锚点
      - `Overview.jsx`
        - 服务组目录与 URL 定位的任务工作区，协调配置与候选范围保存
      - `Upstreams.jsx`
        - Upstream 目录和编辑流程
      - `Scripts.jsx`
        - 剧本目录与详情流程
      - `Profile.jsx`
        - 从 URL session 加载磁带画像，支持会话切换历史；按视图分离统计画像与行为时间线
      - `groups/`
        - `Connection.jsx`：录制与回放的准备、就地开放接入、命令和结果入口
        - `Candidates.jsx`：回放页内的候选剧本选择与保存
        - `Tabs.jsx`：带图标的服务组顶部页签，录制、回放、剧本集、观测与配置直接切换
        - `Timing.jsx`：响应时序的录制、固定延迟、容量模型互斥分支与生效参数
        - `Policy.jsx`：运行策略的任务分区；默认接入方式仅在 default 组编辑
        - `Script.jsx`：组内实际副本只读视图
      - `observation/`
        - `Overview.jsx`：全局及组内会话目录
        - `Events.jsx`：URL 筛选的事件列表
        - `Session.jsx`：会话与关联资产画像
      - `scripts/UseScript.jsx`：选择目标组并设置回放候选或录制目标
      - `scripts/Catalog.jsx`：剧本目录的主次信息、模型来源和行内操作
      - `settings/Settings.jsx`：统一系统设置页签及全局用量、采集与诊断
      - `Governance.jsx`
        - 治理策略与计费指标
      - `tools/`
        - `Connections.jsx`：MCP 会话上游绑定与 E2B 接入配置说明
        - `Catalog.jsx`：请求工具目录并区分未支持、空目录、列表和请求失败
        - `Library.jsx`：MCP 录制数据、E2B 轨迹查询与回放会话
        - `Resources.jsx`：以 URL 保存 LLM 与工具分类
    - `components/`
      - `navigation/`
        - `PageTabs.jsx`：统一页面与页内页签、图标和窄屏选中项定位
        - `useDisclosureScroll.js`：折叠时保持滚动位置，仅在页尾不足时保留必要滚动空间
        - `Icon.jsx`：主导航与服务组页签共用的线性图标
        - `Resource.jsx`：取消过期请求和重试
        - `Unsaved.jsx`：未保存修改的离开保护
      - `layout/`
        - `AppShell.jsx`
          - 品牌区、分组主导航、工作区和支持 Escape 关闭的移动端折叠菜单
      - `script_mapping/`
        - `ScriptMappingExplorer.jsx`
          - 组合映射浏览器并持有唯一选中状态
        - `MatchEntryRail.jsx`
          - Entry 导航线、摘要按钮与键盘导航
        - `MappingInspector.jsx`
          - 当前映射的主从详情容器
        - `MatchConditionPanel.jsx`
          - prefix、exact 与 structured 条件展示
        - `ResponseInspector.jsx`
          - 响应指标、Chunk 流与 Tool Call 展示
        - `entryIdentity.js`
          - 从 `match_key` 生成稳定 Entry 标识并检测冲突
      - `forms/`
        - `Help.jsx`：支持悬停、点击和键盘的就地说明
        - `Switch.jsx`：启用开关
        - `RadioGroup.jsx`：统一单选列表、选项说明与长列表搜索
        - `labels.js`：配置字段、选项与解释的中文展示；候选选择直接显示实际生效策略
      - `primitives/`
        - `CollapsibleSection.jsx`
          - 统一的功能区标题、默认折叠状态与内容边界
        - `Button.jsx`
          - 按钮语义与视觉变体
        - `Panel.jsx`
          - 标准内容面板与可点击的页面标题路径
        - `FormField.jsx`
          - 标签、说明和控件布局
        - `DataTable.jsx`
          - 响应式表格容器与空状态
        - `CodeBlock.jsx`
          - 代码与 JSON 展示
        - `Status.jsx`
          - 状态标签、提示和指标卡
      - `AgentRunGuide.jsx`
        - Agent 连接命令生成流程
      - `HookPlanEditor.jsx`
        - Hook 完整计划编辑与发布流程
      - `SchemaForm.jsx`
        - schema 驱动的递归表单；单字段对象省略外层标题，策略枚举使用中文单选
    - `styles/`
      - `tokens.css`
        - 白色与浅灰表面、灰阶文字、蓝色主操作、4px 圆角和 0.33s 动画令牌
      - `base.css`
        - reset、400–500 字重排版、默认无下划线的灰阶链接及悬停反馈、统一原生按钮表单和键盘焦点基线
      - `components.css`
        - 留白侧栏、无阴影面板、指标、表格与共享控件样式
      - `pages.css`
        - 领域页面、剧本节点和遥测布局样式
      - `responsive.css`
        - 移动、平板和减少动画偏好的覆盖规则

## 导入方向

- `main.jsx`
  - 依赖 `App.jsx`
  - 依赖 `styles/`，样式文件不导出 JavaScript API
- `App.jsx`
  - 依赖 `components/layout/AppShell.jsx`
  - 依赖 `pages/`
  - 依赖 `api.js`
- `pages/`
  - 依赖 `components/primitives/`
  - 依赖需要的领域组件
  - 依赖 `api.js`
- 领域组件
  - 依赖 `components/primitives/`
  - 按需依赖 `api.js` 和 `schema.js`
- `components/script_mapping/`
  - 由 `Scripts.jsx` 传入规范化 Entry 数据，不自行请求页面数据
  - 仅通过 `ScriptMappingExplorer.jsx` 暴露公共组件入口，其余文件保持目录内部实现
  - `ScriptMappingExplorer.jsx` 持有选中的 `entryKey`；子组件通过属性接收状态和事件
  - `entryIdentity.js` 只依赖领域数据，不依赖 React 或 CSS
- `components/primitives/`
  - 只依赖 React 和 CSS class 契约
  - `CollapsibleSection.jsx` 不感知领域数据；连接端点、Hook 计划和请求映射浏览器通过组合提供标题与内容
- `api.js` 与 `schema.js`
  - 不依赖 React、页面或组件

## 拆分规则

- 页面负责数据加载和用例编排，不重复实现按钮、面板、表单行、表格容器、代码块和状态表达。
- 领域组件必须形成可描述的完整功能，如“生成 Agent 命令”或“编辑 Hook 计划”，不能只因视觉边框而抽象。
- 基础控件保持无领域知识，通过 `variant`、`tone` 和组合内容表达差异。
- 可折叠的领域功能区必须组合 `CollapsibleSection`，禁止在各领域组件内复制 `aria-expanded`、标题栏和 chevron 实现。
- 动态数据值允许使用 React 属性；稳定的视觉值必须进入 CSS 设计令牌或语义 class。
- 单组件接近 500 行前按用例或可独立验证的视图拆分；禁止继续扩张多用途页面组件。
- 新增控件前先确认现有基础控件是否能组合完成，避免同义组件和不必要导出。
- `script_mapping/` 保持不超过 7 个文件；继续增长时按 `condition/`、`response/` 子目录拆分，每个子目录使用入口文件声明边界，禁止把实现重新堆回页面。

## 静态帮助

帮助正文统一维护在 `docs/manual/`。`cargo build --release -p agent-cassette-web` 通过 `web/build.rs` 调用本地 `npm run build`，将首页和引用的 Markdown 文档转换为含标题、HTML 正文与章节目录的 JSON，连同引用资源输出到 `web/dist/help-content/`，同时生成控制台资源。Cargo 监听文档、引用资源、前端源码和构建配置的变化。构建需要本地已安装 Node.js、npm 和前端依赖，不自动安装依赖。开发服务通过同一生成器提供 `/help-content/`。

控制台侧栏通过应用路由打开 `/help/`，帮助正文承载在右侧工作区，保留主导航与选中状态，不生成独立页面外壳或返回控制台入口。`/help/*` 页面路由由 BFF 返回应用入口，文档资源由 `/help-content/*` 静态托管。文档中的内部链接通过应用路由切换，章节锚点、刷新和浏览器历史保持可用。

本页目录按二至六级标题生成嵌套列表，桌面显示在正文旁，窄屏置于正文上方并限制高度。帮助样式仅作用于文档容器，不覆盖应用导航、按钮与全局排版。生成内容无需核心 API、浏览器 Markdown 解析或外部 CDN。

## 页面地址

页面地址与作用域见 [页面与控件布局](01-controls-layout.zh.md)。React Router 管理对象地址、筛选和浏览器历史。BFF 显式注册页面路由，直接访问详情时返回应用入口。缺失静态资源及未知地址返回 404。

## 查询接口

`src/gateway/control/observation.rs` 提供会话目录、近期事件筛选和组内副本详情。通过组管理与遥测读取接口获取数据，不直接访问仓库目录。`resources/` 承载画像、sidecar 和上游入口，`settings.rs` 承载全局设置。

`web/ui/e2e/` 使用真实核心进程、真实 BFF 和独立操作目录。Playwright 执行浏览器工作流程及 API 隔离回归，不替换网络响应。

帮助页面通过 Vite 虚拟模块读取构建生成的文档集合，切页同步更新正文、路径和目录，不发起逐页请求或显示加载占位。开发服务在 Markdown 变更时使文档模块失效并刷新页面。
