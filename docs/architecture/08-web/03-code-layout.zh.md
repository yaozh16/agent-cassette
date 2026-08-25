# Web UI 代码布局

Web UI 采用应用、页面、领域组件、基础控件、样式和数据工具六层。目录结构表达依赖方向，具体页面不能反向导入应用层。

- `web/ui/`
  - `index.html`
    - HTML 入口和页面元信息
  - `src/`
    - `main.jsx`
      - React 挂载入口
      - 引入全局样式入口
    - `App.jsx`
      - 当前页面选择
      - schema 初始化
      - 跨页面错误状态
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
      - `Telemetry.jsx`
        - 遥测筛选、轨迹和校准流程
      - `Governance.jsx`
        - 治理策略与计费指标
    - `components/`
      - `layout/`
        - `AppShell.jsx`
          - 品牌区、主导航、工作区和移动端导航
      - `primitives/`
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
- `components/primitives/`
  - 只依赖 React 和 CSS class 契约
- `api.js` 与 `schema.js`
  - 不依赖 React、页面或组件

## 拆分规则

- 页面负责数据加载和用例编排，不重复实现按钮、面板、表单行、表格容器、代码块和状态表达。
- 领域组件必须形成可描述的完整功能，如“生成 Agent 命令”或“编辑 Hook 计划”，不能只因视觉边框而抽象。
- 基础控件保持无领域知识，通过 `variant`、`tone` 和组合内容表达差异。
- 动态数据值允许使用 React 属性；稳定的视觉值必须进入 CSS 设计令牌或语义 class。
- 单组件接近 500 行前按用例或可独立验证的视图拆分；禁止继续扩张多用途页面组件。
- 新增控件前先确认现有基础控件是否能组合完成，避免同义组件和不必要导出。
