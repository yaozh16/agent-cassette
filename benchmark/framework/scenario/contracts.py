"""场景可继承结果、指标和报告，框架仅依赖这些公共字段。"""
from dataclasses import dataclass, field
from typing import Generic, TypeVar


@dataclass(frozen=True)
class Case:
    """一个测量点对应报告中的一行，框架为它启动独立的 Cassette 进程。"""

    group: str = field(metadata={"description": "配置组名，对应 --group"})
    dataset: str = field(metadata={"description": "输入数据集名称"})
    concurrency: int = field(metadata={"description": "目标并发数"})


@dataclass(frozen=True, kw_only=True)
class ScenarioResult:
    """run() 返回的终态。框架仅在 completed 时继续执行下一测量点。"""

    status: str = field(metadata={"description": "执行终态"})
    error: str | None = field(default=None, metadata={"description": "失败原因，正常完成时为 null"})


@dataclass(frozen=True, kw_only=True)
class ScenarioMetrics:
    """派生类的字段按声明顺序显示，metadata 中的 label 指定列名和单位。"""


ResultT = TypeVar("ResultT", bound=ScenarioResult)


@dataclass(frozen=True, kw_only=True)
class ScenarioReport(Generic[ResultT]):
    """场景保留原始执行结果，可在派生类中添加明细和参数。"""

    result: ResultT = field(metadata={"description": "场景执行结果"})
    description: str = field(metadata={"description": "场景与测量条件"})
    metrics: ScenarioMetrics = field(metadata={"description": "场景指标，缺失值记为 null"})
