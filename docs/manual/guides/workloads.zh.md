# 负载回放

## 启动

在仓库根目录使用已有配置启动核心服务。

```bash
cargo build --release
./target/release/agent-cassette -d -c config.toml
```

## 生命周期测量

实验控制器通过 `POST /internal/workloads/jobs` 在请求内传入任务模板。控制器负责启动 AgentENV、分配沙箱模板和管理待命进程池。每个沙箱对应 `templates` 中的一个位置。无需注册数据集或负载池。

```json
{
  "job_template": {
    "name": "lifecycle",
    "runtime": {"api_host": "127.0.0.1", "api_port": 28651, "key_path": "/var/lib/aenv/secrets/api-key"},
    "lifecycle": {
      "templates": ["my-sandbox", "my-sandbox"],
      "batch_size": 2, "rounds": 3, "wait_for_release": true,
      "request_timeout_sec": 120, "sandbox_timeout_sec": 86400
    }
  }
}
```

第 0 轮使用一个沙箱试跑。开启 `wait_for_release` 时，控制器从 `GET /internal/workloads/jobs/{id}` 看到 `awaiting_release` 后，在 120 秒内调用 `POST /internal/workloads/jobs/{id}/release` 放行。正式轮依次创建、暂停、恢复和删除。每批并发执行，当前阶段的全部批次结束后才进入下一阶段。

创建成功要求 HTTP 2xx 且返回非空的 `sandboxID`。恢复成功要求 HTTP 201 且返回的 `sandboxID` 与请求一致。HTTP 200 表示沙箱已经在运行，计为恢复失败。

`GET /internal/workloads/jobs/{id}/report` 的 `lifecycle` 字段包含逐请求记录、批次耗时和未清理的沙箱。请求失败或取消后，任务等待当前批次结束，再清理剩余沙箱。

## Full 完整回放

在 Web 的「负载回放」中完成以下操作，或使用对应的 REST 接口。表中的路径均相对于 `/internal/workloads`。

| 操作 | 接口 | 内容 |
|---|---|---|
| 注册数据集 | POST /datasets | 名称、包含 manifest.csv 的目录、轨迹目录和可选沙箱模板映射 |
| 创建负载池 | POST /profiles | 数据集名称及每条轨迹的沙箱模板和权重 |
| 创建任务模板 | POST /templates | AgentENV 连接、沙箱规格、回放方式和测量配置 |
| 预览 | POST /jobs/preview | 选择任务模板、负载池和并发数，只读生成计划 |
| 提交 | POST /jobs | 引用已注册名称，可覆盖本次测量和调度参数 |
| 查看结果 | GET /jobs/{id}/report | 测量完整性、清理状态、各轮结果和资源统计 |

已有负载池和任务模板分别通过 `PUT /profiles/{name}` 与 `PUT /templates/{name}` 更新。提交任务不会修改已保存的资源。

```json
{
  "job_template": "continuous",
  "workload_profile": "sample",
  "concurrency": 1,
  "measurement": {"mode": "full", "cycles": 1, "repeats": 1}
}
```

Full 按完整加权周期回放，`tasks_per_shard` 表示单轮分片任务数，`planned_tasks` 包含全部轮次。Quick 按时间窗口测量成功命令吞吐，无固定任务总数。

## 查询和清理 Job

路径均相对于 `/internal/workloads`。列表默认返回最多 100 条记录。将本页最后一条记录的 `job_id` 作为下一页的 `after`。

| 接口 | 操作 |
|---|---|
| `GET /jobs?after=0&limit=50` | 读取一页 Job 状态 |
| `GET /jobs/{id}` | 查询指定 Job |
| `DELETE /jobs/{id}` | 删除指定的已结束 Job |
| `DELETE /jobs?before=1798000000` | 删除 `finished_at` 早于指定 Unix 时间戳（秒）的 Job |
| `DELETE /jobs?keep=100` | 在已结束的 Job 中保留 ID 最大的 100 个，删除其余记录 |

删除操作返回 `deleted` 数量，同时移除 Job 元数据、报告、任务明细和采样数据。排队中、准备中、运行中和清理中的 Job 均保留。同时指定 `before` 和 `keep` 时，只删除满足两项条件的记录。省略两项时不执行批量删除。

Job 元数据存放在运行目录的 `workloads/jobs.redb` 中，报告和明细存放在 `workloads/results/{id}/`。

## 轨迹预热

每个回放 Job 在首轮计时前预热负载池选中的完整轨迹。各分片和轮次共享编码后的命令与延迟，每个任务独立推进，Job 结束后释放。

Quick 的 `warmup_sec` 控制正式采样前的实际回放时间。设为零仍会预热轨迹。

## 运行环境

配置 `runtime.server` 和 `runtime.server_config` 后，Agent Cassette 管理服务和资源。连接已有服务时，填写 API 地址和密钥文件，服务的启停由外部管理。

```mermaid
sequenceDiagram
    participant U as Web 或 REST 客户端
    participant C as Agent Cassette
    participant A as AgentENV
    U->>C: 提交任务
    C-->>U: job_id
    C->>C: 出队后预热所选轨迹
    opt 托管服务
        C->>A: 启动服务
    end
    C->>A: 创建沙箱、执行命令、删除沙箱
    opt 托管服务
        C->>A: 停止服务
    end
    U->>C: 查询报告
    C-->>U: 执行结果与测量指标
```

任务状态 `completed` 表示执行已结束。轨迹成功率、命令非零退出、窗口截断及清理结果分别统计。
