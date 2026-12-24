"""场景生命周期与数据契约。"""
from abc import ABC, abstractmethod
from threading import Event
from typing import Generic, Iterable, TypeVar

from ..measurement.contracts import Measurement
from .contracts import Case, ResultT, ScenarioReport
from .registry import ScenarioRegistry

ReportT = TypeVar("ReportT", bound=ScenarioReport)


class Scenario(ABC, Generic[ResultT, ReportT], metaclass=ScenarioRegistry):
    """每个场景入口定义一个可无参构造的具体子类，类型参数分别指定执行结果和报告。

    框架先调用 cases() 并筛选配置组。有匹配项时，框架调用一次 prepare()，
    用同一场景实例依次执行各测量点，最后调用 cleanup()。

    每个测量点的调用顺序为 processes → setup() → run() → collect()。
    框架负责启停 Cassette，场景负责管理自己的外部依赖。
    """

    @abstractmethod
    def cases(self) -> Iterable[Case]:
        """按执行顺序生成测量点。此时服务尚未启动，场景只需读取配置。"""
        ...

    @abstractmethod
    def prepare(self) -> None:
        """启动各测量点共用的外部服务，等待它们就绪后返回。"""
        ...

    @property
    @abstractmethod
    def processes(self) -> dict[str, int]:
        """返回需要单独采样的进程名到 PID 的映射，无额外进程时返回空字典。

        框架已使用 cassette 标识主进程。报告按首个测量点的进程名和顺序排列各列。
        """
        ...

    @abstractmethod
    def setup(self, case: Case, url: str) -> None:
        """通过当前 Cassette 的根地址 url 准备本测量点所需的资源。

        框架已采集空闲 RSS。准备工作计入进程峰值内存，Job 计时和 CPU 采样尚未开始。
        """
        ...

    @abstractmethod
    def run(self, case: Case, stop: Event) -> ResultT:
        """执行负载并等待结束，返回供 collect() 读取的场景结果。

        框架只在本方法执行期间测量 Job 耗时和 CPU 时间。
        当 stop 被设置时，场景负责取消当前任务，等待清理完成后返回终态。
        """
        ...

    @abstractmethod
    def collect(self, result: ResultT, measurement: Measurement) -> ReportT:
        """在 Cassette 停止前读取明细并组装报告，框架已结束采样。

        result 是 run() 返回的对象。measurement 包含本次的进程资源和耗时，
        例如 measurement.cassette.cpu_sec 是主进程的用户态与内核态 CPU 秒数之和。

        派生报告通过 result 保留执行结果。框架负责组装测量点并序列化，
        Markdown 按 metrics 的字段顺序展示各列，缺失值用 None 表示。
        """
        ...

    @abstractmethod
    def cleanup(self) -> None:
        """释放场景已获取的资源。即使 prepare() 中途失败，框架也会调用本方法。"""
        ...
