"""按目录前缀发现可用场景，按需导入选中的实现。"""
from importlib import import_module

from .. import ROOT
from .interface import Scenario
from .registry import ScenarioRegistry


class ScenarioFactory:
    """场景路径与 Python 模块名的转换仅在工厂内完成。"""

    @staticmethod
    def discover(prefix: str = ".") -> list[str]:
        """列出匹配目录的场景路径，不加载场景依赖。"""
        base = ROOT / "scenarios"
        paths = (p.parent.relative_to(base) for p in base.rglob("scenario.py"))
        return sorted(str(path) for path in paths if path.is_relative_to(prefix))

    @staticmethod
    def create(name: str) -> Scenario:
        """导入场景入口，由注册表取得具体类，为本次执行创建新实例。"""
        module = import_module("scenarios." + name.replace("/", ".") + ".scenario")
        implementation = ScenarioRegistry.resolve(module.__name__)
        return implementation()
