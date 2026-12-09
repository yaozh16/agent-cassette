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
      - 独立帮助页面的排版与响应式样式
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
      - `Overview.jsx`
        - 服务组总览与组策略编排
      - `Upstreams.jsx`
        - Upstream 目录和编辑流程
      - `Scripts.jsx`
        - 剧本目录与详情流程
      - `Profile.jsx`
        - 从 URL session 加载磁带画像，支持会话切换历史
      - `Telemetry.jsx`
        - 遥测筛选、轨迹和校准流程
      - `Governance.jsx`
        - 治理策略与计费指标
    - `components/`
      - `layout/`
        - `AppShell.jsx`
          - 品牌区、主导航、工作区和移动端导航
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
      - `primitives/`
        - `CollapsibleSection.jsx`
          - 统一的功能区标题、默认折叠状态与内容边界
        - `Button.jsx`
          - 按钮语义与视觉变体
        - `Panel.jsx`
          - 标准内容面板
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
        - schema 驱动的递归表单
    - `styles/`
      - `tokens.css`
        - 主题颜色、字体、间距、圆角、阴影和动画令牌
      - `base.css`
        - reset、排版和原生表单基线
      - `components.css`
        - 壳层与共享控件样式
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

帮助正文统一维护在 `docs/manual/`。`cargo build --release -p agent-cassette-web` 通过 `web/build.rs` 调用本地 `npm run build`，将首页和引用的 Markdown 文档转换为 HTML，连同引用资源输出到 `web/dist/help/`，同时生成控制台资源。Cargo 监听文档、引用资源、前端源码和构建配置的变化。构建需要本地已安装 Node.js、npm 和前端依赖，不自动安装依赖。开发服务通过同一生成器提供 `/help/`。

控制台侧栏通过普通链接打开 `/help/`。帮助页面包含返回控制台、使用手册首页和本页目录链接。本页目录按二至六级标题生成嵌套列表，子章节挂在最近的上级标题下，桌面和移动端均保留层级缩进。Web BFF 使用现有静态文件服务托管帮助，无需核心 API、浏览器 Markdown 解析或外部 CDN。

## 页面地址

`/` 跳转到 `/overview`。控制台页面使用 `/overview`、`/upstreams`、`/scripts`、`/scripts/:id`、`/profile?session=<id>`、`/telemetry` 和 `/governance`。浏览器历史记录保存页面切换，刷新和直接访问由 Web BFF 返回应用入口。未知地址和缺失的静态资源返回 404。帮助文档使用 `/help/` 下的独立 HTML 地址。
