# Agent Cassette 性能测试

## 运行测试

Benchmark 需要 Linux 和 Python 3.11 或更高版本。请先停止正在运行的 Agent Cassette，再从仓库根目录执行以下命令。

```bash
cargo build --release
./benchmark/run
```

Benchmark 使用仓库根目录的 `config.toml` 和现有数据目录。每个测量点开始时，Benchmark 通过 `agent-cassette -d -c config.toml` 启动新进程，结束时调用 `agent-cassette stop`。

你可以按 Ctrl-C 中断测试。Benchmark 会取消当前 Job，等待清理完成后退出。

### 选择测试范围

Benchmark 默认运行全部场景。你可以指定目录前缀或完整场景路径，并用 `--group` 选择配置组。

| 目的 | 命令 |
|---|---|
| 列出可用场景 | `./benchmark/run --list` |
| 运行全部 Workload 场景 | `./benchmark/run workload` |
| 只测连续回放 | `./benchmark/run workload/replay/aenv-sandbox --group continuous` |

## 测试场景

### Workload 回放

Benchmark 在测量前通过 Cargo 构建并启动 `support/aenv-simulator/` 下的 AgentENV 模拟服务。[场景配置](scenarios/workload/replay/aenv-sandbox/config.toml)中的 `support.host` 和 `support.port` 指定监听地址。

模拟服务使用 Rust 和 Tokio 多线程处理 HTTP 请求，通过 Connect 返回预编码的成功事件。它不实际执行命令，因此吞吐反映的是 Agent Cassette 与模拟服务之间的回放性能。

#### 回放方式

Benchmark 从 `scenarios/workload/replay/aenv-sandbox/groups/` 读取配置组，为每个配置组与并发数的组合提交一个 Full Job。

| 配置组 | Agent Cassette 的回放行为 |
|---|---|
| `continuous` | 在同一个运行中的沙箱内连续执行命令 |
| `pause-resume` | 创建沙箱后暂停，每条命令执行前恢复，执行后再次暂停 |

Benchmark 按 `dataset/tiny/workload/manifest.csv` 中的清单等权分配轨迹，每轮运行足够覆盖目标并发数的完整周期。

Agent Cassette 在回放前预热完整轨迹。Benchmark 在正式测量前按场景配置执行预跑。

#### 修改配置与复用资源

Benchmark 通过 Workload REST API 创建缺失的资源，直接复用同名资源。Agent Cassette 持久化每次运行的 Job 和任务明细。

| 资源 | Benchmark 使用的名称 |
|---|---|
| 数据集、负载池 | `benchmark-workload-<数据集名>` |
| 任务模板 | `benchmark-workload-<配置组名>` |

你可以直接在场景配置中调整并发数和轮次。Benchmark 在下次提交 Job 时读取这些参数。

更换轨迹集合时，请将新数据集放在 `benchmark/dataset/<新名称>/workload/`，再把场景配置中的 `dataset.name` 改为新名称。

更改回放参数、模拟服务地址或沙箱规格时，请为受影响的配置组另取文件名。比如将 `continuous.toml` 改名为 `continuous-paced.toml` 后，Benchmark 会创建任务模板 `benchmark-workload-continuous-paced`。

## 查看报告

Benchmark 在终端打印 `benchmark/reports/<运行时间>/report.md` 的路径。每行结果对应一个配置组、数据集和并发数组合。

同目录的 `environment.jsonc` 记录主机和 Git 版本，`results.jsonc` 的每个元素对应一个测量点。两份文件都包含字段注释，请使用支持 JSONC 的工具读取。

| JSONC 字段 | 内容 |
|---|---|
| `scenario` | 场景路径 |
| `case` | 本测量点的配置组、数据集和并发数 |
| `measurement` | 启动时间、运行时间及各进程的 CPU 和内存数据 |
| `report.result` | 执行终态和错误信息，Workload 还记录 Job ID 和提交参数 |
| `report.metrics` | 场景指标，字段名和单位见各场景定义 |
| `report.parameters` | Workload 的回放配置、预热策略、预跑轮数和模拟服务参数 |
| `report.details` | Job 清理结果、命令与轨迹计数、API 耗时和各批次明细 |

| 指标 | 口径 |
|---|---|
| Startup s | 启动至服务就绪的时间 |
| Job s | 提交至 Benchmark 轮询到终态的时间，轮询间隔为 20 ms |
| CPU µs/cmd | Agent Cassette 在 Job 期间的用户态和内核态 CPU 时间之和除以实际命令数，包含轨迹准备和预跑 |
| Idle | Agent Cassette 就绪时的常驻内存（RSS），单位 MiB |
| Peak | 进程从启动到本次测量结束期间的最高 RSS，单位 MiB |
| Final | Job 结束时的 RSS，单位 MiB |
| Growth | Peak 减去 Idle，单位 MiB |
| Cmd/s | 正式批次执行的命令总数除以正式批次总耗时（秒） |
| Traces/s | 正式批次成功完成的轨迹总数除以正式批次总耗时（秒） |
| P50、P95、P99 | 正式批次耗时按最近秩计算的分位数，单位 ms |

Benchmark 从 Linux 进程时钟读取 CPU 时间，短任务的读数受时钟粒度影响。

Benchmark 分别列出 Agent Cassette 和模拟服务的 CPU 与内存数据。由于同一场景的各测量点共用模拟服务，模拟服务的 Peak 表示该进程截至当前测量点的最高 RSS。

## 扩展场景

请在 `scenarios/<场景路径>/scenario.py` 中定义一个可无参构造的 [Scenario](framework/scenario/interface.py) 子类。场景路径支持多级目录，例如 [`workload/replay/aenv-sandbox`](scenarios/workload/replay/aenv-sandbox/scenario.py)。
