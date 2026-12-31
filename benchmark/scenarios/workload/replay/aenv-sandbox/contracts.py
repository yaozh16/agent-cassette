"""Workload 场景的执行结果、REST 数据和报告字段。"""
from dataclasses import dataclass, field

from framework.scenario.contracts import ScenarioMetrics, ScenarioReport, ScenarioResult


@dataclass(frozen=True)
class FullMeasurement:
    cycles: int = field(metadata={"description": "每轮执行的完整加权周期数"})
    repeats: int = field(metadata={"description": "Job 总轮数，包含预跑和正式测量"})
    mode: str = field(default="full", metadata={"description": "Job 测量模式"})


@dataclass(frozen=True)
class JobRequest:
    job_template: str = field(metadata={"description": "已注册的任务模板名称"})
    workload_profile: str = field(metadata={"description": "已注册的负载池名称"})
    concurrency: int = field(metadata={"description": "提交 Job 时指定的并发数"})
    measurement: FullMeasurement = field(metadata={"description": "本次 Job 的测量参数"})


@dataclass(frozen=True, kw_only=True)
class WorkloadResult(ScenarioResult):
    """任务终态与原始请求，用于计时结束后查询明细。"""

    job_id: int = field(metadata={"description": "Agent Cassette 分配的 Job ID"})
    job: JobRequest = field(metadata={"description": "通过 REST API 提交的 Job 参数"})


@dataclass(frozen=True)
class Batch:
    """原生 Full 批次数据和该轮任务实际执行的命令总数。"""

    started_at: float = field(metadata={"description": "批次开始时间（Unix 秒）"})
    completed_at: float = field(metadata={"description": "批次结束时间（Unix 秒）"})
    elapsed_sec: float = field(metadata={"description": "批次耗时（秒）"})
    total: int = field(metadata={"description": "本批次完成的轨迹总数"})
    succeeded: int = field(metadata={"description": "本批次成功的轨迹数"})
    slot_utilization: float = field(metadata={"description": "成功轨迹累计耗时占全部并发槽位可用时长的比例"})
    tasks_per_sec: float = field(metadata={"description": "本批次每秒完成的轨迹数"})
    commands: int = field(metadata={"description": "本批次实际执行的命令数"})


@dataclass(frozen=True)
class Counts:
    steps: int = field(metadata={"description": "成功退出的命令数"})
    nonzero: int = field(metadata={"description": "非零退出的命令数"})
    timeouts: int = field(metadata={"description": "超时的命令数"})
    errors: int = field(metadata={"description": "发生执行错误的命令数"})
    traces: int = field(metadata={"description": "成功完成的轨迹数"})
    failed_traces: int = field(metadata={"description": "失败的轨迹数"})


@dataclass(frozen=True)
class ApiTiming:
    count: int = field(metadata={"description": "API 调用次数"})
    total_sec: float = field(metadata={"description": "累计调用耗时（秒）"})
    max_sec: float = field(metadata={"description": "最长单次调用耗时（秒）"})


@dataclass(frozen=True)
class JobDetails:
    cleanup_succeeded: bool = field(metadata={"description": "Job 资源清理是否成功"})
    counts: Counts = field(metadata={"description": "包含预跑在内的命令和轨迹计数"})
    api_summary: dict[str, ApiTiming] = field(metadata={"description": "按 API 操作统计的调用时长"})
    batches: list[Batch] = field(metadata={"description": "按执行顺序排列的全部批次，含预跑"})


@dataclass(frozen=True, kw_only=True)
class WorkloadMetrics(ScenarioMetrics):
    """字段名用于 JSONC，列名与单位用于 Markdown。"""

    job_id: int = field(metadata={"label": "Job", "description": "对应的 Agent Cassette Job ID"})
    cpu_us_per_command: float | None = field(
        metadata={"label": "CPU µs/cmd", "description": "每条命令的 Agent Cassette CPU 时间（微秒），含准备和预跑"}
    )
    commands_per_sec: float | None = field(
        default=None,
        metadata={"label": "Cmd/s", "description": "正式批次每秒执行的命令数"}
    )
    traces_per_sec: float | None = field(
        default=None,
        metadata={"label": "Traces/s", "description": "正式批次每秒成功完成的轨迹数"}
    )
    p50_ms: float | None = field(
        default=None,
        metadata={"label": "P50 ms", "description": "正式批次耗时的第 50 百分位（毫秒）"}
    )
    p95_ms: float | None = field(
        default=None,
        metadata={"label": "P95 ms", "description": "正式批次耗时的第 95 百分位（毫秒）"}
    )
    p99_ms: float | None = field(
        default=None,
        metadata={"label": "P99 ms", "description": "正式批次耗时的第 99 百分位（毫秒）"}
    )


@dataclass(frozen=True)
class WorkloadParameters:
    """记录实际使用的回放配置和模拟服务参数。"""

    warmup_repeats: int = field(metadata={"description": "吞吐和延迟统计排除的起始轮数"})
    replay: dict[str, object] = field(metadata={"description": "已注册任务模板中的回放配置"})
    support: dict[str, object] = field(metadata={"description": "模拟服务的监听地址和沙箱模板规格"})
    prewarm: str = field(default="full-trace", metadata={"description": "Agent Cassette 的轨迹预热策略"})


@dataclass(frozen=True, kw_only=True)
class WorkloadReport(ScenarioReport[WorkloadResult]):
    """场景报告组合原生明细、运行参数和可展示的指标。"""

    metrics: WorkloadMetrics = field(metadata={"description": "Workload 汇总指标"})
    details: JobDetails = field(metadata={"description": "Job 的原始统计与各批次明细"})
    parameters: WorkloadParameters = field(metadata={"description": "当前测量点的回放与模拟服务参数"})
