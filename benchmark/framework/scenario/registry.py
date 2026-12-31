"""在模块导入时按模块名注册具体场景，抽象基类不参与注册。"""
from abc import ABCMeta
from inspect import isabstract
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from .interface import Scenario


class ScenarioRegistry(ABCMeta):
    """每个场景入口模块对应一个具体实现，类名由场景自行选择。"""

    _classes: dict[str, type["Scenario"]] = {}

    def __init__(cls, name, bases, namespace, **kwargs):
        super().__init__(name, bases, namespace, **kwargs)
        if not isabstract(cls):
            ScenarioRegistry._classes[cls.__module__] = cls

    @classmethod
    def resolve(mcls, module: str) -> type["Scenario"]:
        """返回指定模块已注册的场景类型。"""
        return mcls._classes[module]
