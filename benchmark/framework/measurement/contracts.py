"""框架负责采集的时间与进程资源，内存单位为 MiB。"""
from dataclasses import dataclass, field


@dataclass(frozen=True)
class ResidentMemory:
    """Linux 在采样时报告的常驻内存与进程峰值。"""

    rss_mib: float = field(metadata={"description": "采样时的常驻内存（MiB）"})
    peak_mib: float = field(metadata={"description": "进程生命周期内的峰值常驻内存（MiB）"})


@dataclass(frozen=True, kw_only=True)
class ProcessUsage:
    """单个进程在测量点内消耗的 CPU 时间和各阶段内存。"""

    pid: int = field(metadata={"description": "被测进程 ID"})
    cpu_sec: float = field(metadata={"description": "测量期间消耗的用户态和内核态 CPU 时间之和（秒）"})
    idle_mib: float = field(metadata={"description": "Agent Cassette 就绪时的常驻内存（MiB）"})
    peak_mib: float = field(metadata={"description": "进程从启动到本次测量结束的峰值常驻内存（MiB）"})
    final_mib: float = field(metadata={"description": "测量结束时的常驻内存（MiB）"})
    growth_mib: float = field(metadata={"description": "峰值与就绪时常驻内存之差（MiB）"})


@dataclass(frozen=True)
class Measurement:
    """一个测量点的启动时间、负载耗时和按进程名索引的采样结果。"""

    startup_sec: float = field(metadata={"description": "从启动 Agent Cassette 到服务就绪的时间（秒）"})
    job_sec: float = field(metadata={"description": "从提交 Job 到轮询到终态的时间（秒）"})
    processes: dict[str, ProcessUsage] = field(metadata={"description": "按进程名分别统计的资源消耗"})

    @property
    def cassette(self) -> ProcessUsage:
        """只返回 Agent Cassette 的资源消耗。"""
        return self.processes["cassette"]
