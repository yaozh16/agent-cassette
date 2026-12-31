# Agent Cassette 架构图

## 系统上下文

<details>
<summary>展开架构图</summary>

![系统上下文](context.zh.svg)

[查看源文件](context.zh.puml)

</details>

## 容器

<details>
<summary>展开应用与存储</summary>

![应用与存储](containers.zh.svg)

[查看源文件](containers.zh.puml)

</details>

### 核心服务

<details>
<summary>展开组件总览</summary>

![组件总览](core/overview.zh.svg)

[查看源文件](core/overview.zh.puml)

</details>

#### 接入网关

<details>
<summary>展开协议接入与路由</summary>

![协议接入与路由](core/gateway/overview.zh.svg)

[查看源文件](core/gateway/overview.zh.puml)

</details>

##### 服务组路由与隔离

<details>
<summary>展开架构图</summary>

![服务组路由与隔离](core/gateway/service-groups.zh.svg)

[查看源文件](core/gateway/service-groups.zh.puml)

</details>

#### LLM 调用

##### 真实转发

<details>
<summary>展开架构图</summary>

![真实转发](core/llm/forward.zh.svg)

[查看源文件](core/llm/forward.zh.puml)

</details>

##### 会话录制

<details>
<summary>展开架构图</summary>

![会话录制](core/llm/record.zh.svg)

[查看源文件](core/llm/record.zh.puml)

</details>

##### 响应回放

<details>
<summary>展开匹配与响应</summary>

![匹配与响应](core/llm/replay/overview.zh.svg)

[查看源文件](core/llm/replay/overview.zh.puml)

</details>

###### 时延调度

<details>
<summary>展开架构图</summary>

![时延调度](core/llm/replay/latency.zh.svg)

[查看源文件](core/llm/replay/latency.zh.puml)

</details>

#### E2B 工具调用

<details>
<summary>展开转发、录制、响应回放与主动执行</summary>

![转发、录制、响应回放与主动执行](core/tools/modules.zh.svg)

[查看源文件](core/tools/modules.zh.puml)

</details>

#### 控制面

##### 运行策略

<details>
<summary>展开架构图</summary>

![运行策略](core/control/runtime.zh.svg)

[查看源文件](core/control/runtime.zh.puml)

</details>

##### 剧本管理

<details>
<summary>展开架构图</summary>

![剧本管理](core/control/scripts.zh.svg)

[查看源文件](core/control/scripts.zh.puml)

</details>

##### 账号管理

<details>
<summary>展开架构图</summary>

![账号管理](core/control/accounts.zh.svg)

[查看源文件](core/control/accounts.zh.puml)

</details>

#### 上游连接管理

<details>
<summary>展开架构图</summary>

![上游连接管理](core/upstream.zh.svg)

[查看源文件](core/upstream.zh.puml)

</details>

#### 遥测汇聚与导出

<details>
<summary>展开架构图</summary>

![遥测汇聚与导出](core/telemetry.zh.svg)

[查看源文件](core/telemetry.zh.puml)

</details>

### 浏览器管理界面

<details>
<summary>展开界面组件与 Web BFF</summary>

![界面组件与 Web BFF](web/components.zh.svg)

[查看源文件](web/components.zh.puml)

</details>
