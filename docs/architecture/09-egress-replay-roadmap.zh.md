# 全出口确定性回放：场景清单与风险登记

> 状态：**规划搁置**。当前决策：仅实现 MCP 网关（stdio + Streamable HTTP 双传输，已交付）与 LLM 网关；通用 HTTP 拦截暂缓。
> 本文记录完整流量场景分类、架构风险与路线图排序，供后续启动时直接引用。
> 前置阅读：上级目录《观测与回放能力对比.md》（选型依据）、《录制与回放逻辑说明.md》（确定性五道保障）。

---

## 1. 边界现状

| 平面 | 状态 | 交付物 |
|---|---|---|
| LLM（chat completions） | ✅ 已交付 | 统一端点，前缀匹配 + 三档整形 + 故障注入 |
| MCP（stdio） | ✅ 已交付 | shim 直通录制 + canonical 内容寻址回放 |
| MCP（Streamable HTTP） | ✅ 已交付 | remote url 接入 + JSON/SSE 双形态 + 事件级时延回放 |
| 通用 HTTP（VCR） | ⏸ 暂缓 | backup/pre-rewrite 分支有雏形（`src/vcr/`），未移植 |
| 非 HTTP 协议 | ⏸ 暂缓 | git over SSH / WebSocket / gRPC / 裸 TCP |
| 时钟钉扎（faketime） | ⏸ 暂缓 | runner 备注"尚未集成"，与 exec 拦截存在构造期死锁 |

确定性合同（《录制与回放逻辑说明.md》）：**两次运行的任何差异，只能来自被测系统本身**。下文按此标准分类流量。

---

## 2. 流量场景分类（按拦截优先级）

### 第一档：不冻结即破坏回放确定性

| # | 场景 | 具体依赖 | 破坏方式 | 建议匹配键 |
|---|---|---|---|---|
| 1 | 包管理仓库 | `npm install` / `pip install` / `go get` / crates.io / maven | 版本漂移（依赖解析结果两轮不同）；registry CDN 时延差异 | method + path + query（registry URL 天然内容寻址） |
| 2 | Git 托管（HTTPS） | `git clone/fetch/push` | 上游仓库前进、PR diff 变化 | URL + 剥离认证头 |
| 3 | 代码托管 API | GitHub / GitLab REST（读 issue/PR/CI、建 PR） | issue/PR 内容随时间变化 | method + path + body 归一化 |
| 4 | Web 搜索/抓取 | Brave / Tavily / Exa / Wikipedia API / 裸 fetch | 搜索结果实时变化 | host + path + query；**body 需按 host 做易变字段归一**（时间戳、request_id） |
| 5 | Embeddings / RAG 后端 | `/v1/embeddings`（与 chat 同 provider 但**不同端点不同 schema**，LLM 网关未覆盖） | 记忆检索结果漂移 | 同 LLM 平面的归一化思路 |
| 6 | 认证 / token 刷新 | claude-code OAuth 周期性 refresh | 到期时间依赖墙钟；回放时 token 已过期 | host + path，令牌原样回（**依赖假时钟**，见 §5） |

### 第二档：污染测量 / 造成 flaky

| # | 场景 | 问题 | 建议处置 |
|---|---|---|---|
| 7 | 遥测/可观测（Sentry、LangSmith、OTLP、PostHog） | 回放时双倍上报；压测时 SUT 打点与网关自身遥测混淆 | **黑洞**（连接接受后丢弃），不录制 |
| 8 | feature flags / 远程配置 | 两轮 agent 行为不同 | 冻结（录制回放）或黑洞 |
| 9 | 更新检查 / CDN 资产 | 随机时延注入，污染负载画像 | 黑洞 |
| 10 | OCSP / 证书检查 | TLS 栈偶发出网 | 黑洞或容器内预置 |

### 第三档：Agent 集群特有（本平台定位独有）

| # | 场景 | 说明 |
|---|---|---|
| 11 | SUT 内部东西向流量 | 集群成员间通信、共享状态——**这是被测对象本身，绝对不能拦**。出口策略必须按网段或主机名单区分"内部 SUT（放行）"与"外部依赖（冻结）" |
| 12 | SUT 的编排/控制面 | 同上：被测系统的一部分 |

---

## 3. 架构风险清单

### R1. 平面数量失控

**风险**：按场景逐个建平面（LLM 一个、MCP 一个、GitHub 一个……）会无限复制匹配/存储/回放代码。

**对策**：LLM 与 MCP 单独建平面的理由是**流式协议语义**（逐 chunk 时延、SSE 事件流）；其余场景都是普通 request→response，**一个通用 VCR 平面**（透明 MITM + 按 host 路由策略）覆盖全部第一/二档。backup 分支 `src/vcr/` 已有雏形：`host_dispatch` middleware + `fingerprint.rs`（sha256 指纹）+ host 白名单——移植而非重写。

### R2. 出口策略表达力不足

**风险**：只有 record/replay 二元无法表达"遥测黑洞"和"SUT 内部放行"。

**对策**：四路分流——**record / replay / forward / blackhole**，默认拒绝 + 按 host 白名单。这正是上级选型文档规划的"外部 HTTP 平面（出口代理，默认拒绝 + 白名单）"。策略挂载点：配置文件（静态）+ 控制面 API（运行时热切，runner 按 task 切换）。

### R3. 劫持层与 TLS

**风险**：HTTPS 出口需要 MITM 才能观测；agent 容器必须信任网关 CA。

**对策**：
- 容器内 `/etc/hosts` 或 DNS 把出口域名指到网关（runner 已有 hosts 劫持先例：`api.demo.local`）
- 网关持有 MITM CA（repo 已有 TLS 基建：rustls + rustls-pemfile 依赖齐备）
- 注意：hosts 劫持是**逐域名**的，包管理器可能用 IP 直连或 HTTPDNS 绕过

### R4. HTTP/2 天花板

**风险**：GitHub API、Google 系均强制 h2；agrepl 原型只支持 HTTP/1.1——选型文档已点名此为"须修缺陷"。

**对策**：MITM 层需同时终结 h1/h2。reqwest（hyper）支持 h2 客户端；服务端 h2 终结需要 hyper h2 server 或引入 h2 crate。**这是通用 VCR 平面最大的单点技术风险**，启动时先做 spike。

### R5. 匹配粒度与归一化

**风险**：`sha256(method|path|query|sha256(body))` 的精确指纹（backup 的做法）对易变字段（时间戳、request_id、OAuth nonce）过敏——录制和回放两轮必 miss。

**对策**：选型文档点名 agrepl 的另外三个"须修缺陷"：线性扫描（性能）、header 盲配、无时序回放。移植时需：
- 按 host 配置**归一化 profile**（易变字段白名单，同 LLM 平面的 normalize_volatile 思路）
- 指纹索引用 HashMap（非线性扫描）
- 时延回放对齐 `replay_timing = recorded` 语义

### R6. 双向时钟域问题（已实际踩过）

**风险**：AcTrail 的 process lane 与 trace header 存在独立时钟源，VM 挂起后可漂移 8.6 小时（MCP 捕获开发时实测）。通用 VCR 录制的时延数据同样依赖时钟一致性。

**对策**：所有跨源时间戳以网关自身时钟为锚（AcTrail 捕获已实现 header 锚定 + rebase）；VCR 平面的时延天然在网关侧测量，风险较低。

---

## 4. 非 HTTP 确定性源（同一份合同的其余条款）

| 项 | 状态 | 说明 |
|---|---|---|
| 文件系统状态 | ✅ runner 已做 | workspace 快照/恢复（目录级复制） |
| Python 哈希随机化 | ✅ runner 已做 | `PYTHONHASHSEED=0` |
| 墙钟 | ❌ 未做 | faketime 钉扎；**已知阻塞**：与 AcTrail exec 拦截存在构造期死锁（runner 注释），需先解 |
| git 仓库状态 | ✅ runner 已做 | 录放 diff 逐字节判定 |
| 进程熵 / PID | 部分 | 容器一次性运行缓解；PID 复用偶发干扰 AcTrail 关联 |
| SSH / 裸 TCP | ❌ 不做 | git over SSH 禁 key、WebSocket/gRPC 靠容器网络策略阻断 |

---

## 5. 路线图建议（启动顺序）

```
① 通用 VCR 平面     移植 backup src/vcr/ + 四路出口策略 + HTTP/2 spike
                     （一次交付覆盖第一档全部 6 个场景）
② 包仓库/git 预设    host 归一化 profile 预置（SWE-bench 类任务刚需）
③ 遥测黑洞          黑洞路由 + 默认拒绝（压测数据干净化前提）
④ embeddings 端点   挂到现有 LLM 网关路径表（小活，可先行独立做）
⑤ faketime 钉扎     解 exec 拦截死锁后接入 runner（全链确定性最后一块）
```

④ 不依赖 ①①③，可独立先行；① 是其余项的地基。

---

## 6. 决策记录

- **2026-10-30**：MCP 网关双传输交付后，评估全出口拦截范围。决策：**暂缓通用 HTTP 平面**，仅保留 MCP + LLM 双平面。本文作为风险登记与启动蓝本。理由：MCP 已覆盖 agent 工具调用的主流协议；通用 VCR 涉及 HTTP/2 终结（R4 spike 未做）、TLS CA 分发（R3 运维面）、归一化 profile 体系（R5 需按 host 逐个调），启动成本显著高于 MCP 平面。
