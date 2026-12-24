"""框架通过组合保存测量数据和完整的场景派生报告。"""
from dataclasses import dataclass, field

from ..measurement.contracts import Measurement
from ..scenario.contracts import Case, ScenarioReport


@dataclass(frozen=True)
class BenchmarkResult:
    """results.jsonc 中的一个测量点。"""

    scenario: str = field(metadata={"description": "场景目录相对 scenarios/ 的路径"})
    case: Case = field(metadata={"description": "测量点的配置组、数据集和并发数"})
    measurement: Measurement = field(metadata={"description": "框架采集的耗时与进程资源"})
    report: ScenarioReport = field(metadata={"description": "场景生成的结果、指标和明细"})


@dataclass(frozen=True)
class Environment:
    """同一次测试中所有测量点共享的环境信息。"""

    started_at: str = field(metadata={"description": "测试开始时间，含时区"})
    commit: str = field(metadata={"description": "运行 Benchmark 时仓库的 Git 提交"})
    system: str = field(metadata={"description": "操作系统、内核和架构"})
    cpu: str = field(metadata={"description": "处理器型号"})
    logical_cores: int = field(metadata={"description": "逻辑 CPU 数"})
    memory_mib: float = field(metadata={"description": "主机物理内存容量（MiB）"})
    cpu_ticks_per_sec: int = field(metadata={"description": "Linux 进程 CPU 时钟每秒的刻度数"})
    python: str = field(metadata={"description": "运行 Benchmark 的 Python 版本"})
