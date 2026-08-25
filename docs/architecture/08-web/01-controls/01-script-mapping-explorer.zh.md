# 请求映射浏览器控件规范

`ScriptMappingExplorer` 是剧本详情页中浏览已录制请求映射的领域控件，界面名称为“请求映射浏览器”。它采用类似 Git commit rail 的竖线与节点帮助定位 Entry，但不是时间线或历史记录。

## 领域语义

- 一个节点严格对应一个 Script Entry。
  - 输入侧是一个 `MatchKey`。
  - 输出侧是一份 `Response`。
  - 输出侧可以附带一个 `HookOperation`。
  - 固定映射关系为 `MatchKey → Response + Optional HookOperation`。
- 不同的可匹配项目必须显示为不同 Entry，不能把多个请求条件合并成同一个响应节点。
- Entry 的排列只沿用剧本中的存储顺序，便于定位和交流。
  - 连线不表示时间流逝。
  - 连线不表示调用链、依赖关系或因果关系。
  - 控件、CSS class、辅助文本不得使用 `Timeline` 或 `History` 命名。
- 完整请求快照不属于剧本领域模型，也不持久化；Entry 只保存匹配所需的 `MatchKey`，避免重复存储多轮上下文和敏感请求内容。
- `HookPlanEditor` 描述下一次录制使用的计划，不属于任何已经录制的 Entry；已有 Hook 结果只在 `HookOperationInspector` 中只读展示。

## 控件树

- `ScriptMappingExplorer`
  - `CollapsibleSection`
    - `CollapsibleSectionHeader`
      - 标题“请求映射浏览器”
      - 展开或收起指示
    - `CollapsibleSectionContent`
      - 功能说明
      - Entry 总数
      - 匹配类型图例
      - `MatchEntryRail`
        - `EntryRailLine`
        - `MatchEntryButton`
          - `EntryMarker`
          - `EntryOrdinal`
          - `MatchSummary`
            - `MatchTypeLabel`
            - `MatchValuePreview`
          - `EntryResponseSummary`
            - TTFT
            - Chunk 数量
            - Finish reason
          - `EntryCapabilityBadges`
            - Hook 标记
            - Tool Call 标记
      - `MappingInspector`
        - `EmptySelection`
        - `MappingInspectorHeader`
          - Entry 序号
          - 匹配类型
          - 上一个与下一个操作
        - `MatchConditionPanel`
          - `PrefixCondition`
          - `ExactCondition`
          - `StructuredCondition`
          - `MatchExplanation`
        - `MappedBehaviorPanel`
          - `ResponseInspector`
            - `ResponseMetricStrip`
            - `ChunkStreamViewer`
              - `ChunkFragment`
                - `ChunkToken`
                - `ChunkLineBreak`
            - `ToolCallList`
          - `HookOperationInspector`
        - `RawEntryDisclosure`

## 数据与状态归属

- `ScriptsPage` 负责加载剧本、处理加载错误和把 Entry 列表传给控件。
- `ScriptMappingExplorer` 是选中状态的唯一所有者。
  - 状态保存稳定的 `entryKey`，不保存数组下标。
  - 首次加载默认选择第一个有效 Entry。
  - Entry 列表刷新后优先保留仍然存在的选择；原选择消失时回退到第一个有效 Entry。
  - 空列表时不制造虚拟 Entry，显示控件级空状态。
- `entryKey` 从 `match_key` 的规范化表示派生。
  - 对对象字段执行确定性排序后再编码，避免字段顺序导致标识漂移。
  - 数据入口必须检测重复键；重复 `match_key` 属于数据错误，不能靠数组下标消除 React key 冲突。
  - 序号只用于视觉定位和人与人沟通，不作为 React identity。
- `MatchEntryRail` 接收 Entry 摘要、当前 `entryKey` 和选择回调，不持有第二份选择状态。
- `MappingInspector` 只接收当前 Entry；响应、Hook 和原始数据均来自同一个 Entry，禁止跨 Entry 拼接。
- `CollapsibleSection` 只拥有功能区的展开状态；折叠时保留 `ScriptMappingExplorer` 的当前 Entry 选择，重新展开不得跳回首项。

## 匹配类型表达

- `prefix`
  - 中文标签为“对话前缀”。
  - 表示消息内容拼接结果以记录值开头。
  - 正常录制几乎都会生成该类型，因此使用低强调的中性色标记。
- `exact`
  - 中文标签为“精确内容”。
  - 表示消息内容拼接结果必须与记录值完全一致。
  - 主要来自导入或手工构造，使用区别于默认类型的提示标记。
- `structured`
  - 中文标签为“结构条件”。
  - 表示按结构化请求字段匹配。
  - 当拼接后的消息内容为空时可能由录制流程生成，使用区别于默认类型的提示标记。
- 标签必须同时提供文字；颜色只作辅助，不承担类型识别的全部信息。
- `MatchExplanation` 用自然语言解释当前条件，不要求用户从原始 JSON 推断匹配行为。

## 交互状态

- 默认状态
  - `CollapsibleSection` 默认折叠，只显示“请求映射浏览器”标题栏。
  - 首次展开后 Rail 展示所有 Entry 的紧凑摘要，Inspector 展示第一个 Entry 的完整映射。
- 选择状态
  - 点击整个 `MatchEntryButton` 切换 Inspector 内容。
  - 选中项同时具有可见边框、背景和 `aria-current` 或等价语义。
  - Inspector 的上一个与下一个操作与 Rail 使用同一选择入口。
- 键盘状态
  - Entry 摘要使用原生 `button` 语义。
  - Rail 获得焦点后，上、下方向键切换前后 Entry，并同步焦点与详情。
  - `Home` 与 `End` 分别跳到首个和末个 Entry。
  - Tab 顺序先经过 Rail 中当前可操作项，再进入 Inspector 的可操作内容，不能陷入装饰节点。
- 空状态
  - 没有 Entry 时说明“该剧本尚无请求映射”，不显示无意义的连线和序号。
- 长内容状态
  - 匹配值在 Rail 中截断预览，在 `MatchConditionPanel` 中完整展示并允许横向滚动或软换行。
  - 原始 JSON 默认折叠，避免压过主要映射信息。

## 响应内容可视化

- `ResponseMetricStrip` 只展示便于比较的摘要指标：TTFT、Chunk 数量和 finish reason。
- `ChunkStreamViewer` 保留网络 Chunk 边界。
  - 同一 Chunk 中的文本和换行拆成多个同色 `ChunkToken`、`ChunkLineBreak`。
  - 换行通过同色独立块表达，不通过增加原块高度表达。
  - 相邻 Chunk 使用可区分但克制的颜色或标记，不能只靠颜色区分。
- `ToolCallList` 只在响应包含 Tool Call 时出现；Rail 通过能力标记提示其存在。
- `HookOperationInspector` 只在当前 Entry 存在 Hook 时出现，并显示编译期枚举 kind 对应的结构化内容。

## 布局与响应式

- 桌面宽度
  - 使用左侧 Rail、右侧 Inspector 的主从双栏布局。
  - Rail 保持适合扫描的固定或受限宽度。
  - Inspector 占据剩余空间，并可在视口允许时保持 sticky。
  - 竖线位于 Entry marker 中心，不穿过标题或空状态。
- 窄屏与移动端
  - 禁止强制维持左右并排。
  - Rail 变为详情上方的紧凑列表，或采用列表进入详情、返回列表的交互。
  - 主要触控目标至少为 44 × 44 CSS px，横向滚动只用于不可安全折行的技术内容。
- 减少动画偏好
  - 切换 Entry 不依赖位移动画传达状态。
  - 在 `prefers-reduced-motion` 下移除非必要过渡。

## 无障碍约束

- `EntryRailLine` 和 marker 装饰部分必须对辅助技术隐藏。
- Entry 名称至少包含序号、匹配类型和匹配值摘要，不能只朗读“节点”。
- 焦点样式在浅色精密实验台主题中必须具有足够对比度，且不被容器裁切。
- Inspector 更新后不强制抢夺焦点；键盘用户仍停留在所选 Entry，可继续顺序浏览。
- 状态、Hook、Tool Call 和匹配类型均需文字或可访问名称，不能仅通过颜色、位置或图形表达。

## 禁止模式

- 禁止命名为 `Timeline`、`History`、执行链或调用链。
- 禁止一个节点包含多个不同 `MatchKey`，或把 request、response、hook 拆成相互失去对应关系的独立列表。
- 禁止默认展开所有 Entry 的完整内容，导致页面形成等高长卡片流。
- 禁止 Rail 与 Inspector 各自保存选择状态。
- 禁止使用数组下标作为稳定 Entry identity。
- 禁止用换行撑高 Chunk block；换行必须切分为同色子块。
- 禁止在剧本级或 Entry 级重新引入完整请求快照；未来 Hook 计划也不得误画成某个已有 Entry 的组成部分。
