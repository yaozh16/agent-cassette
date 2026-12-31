"""Publish completed points incrementally so interrupted runs retain results."""
from datetime import datetime

from .. import ROOT
from . import environment, jsonc, markdown
from .contracts import BenchmarkResult


class Report:
    def __init__(self):
        self.rows: list[BenchmarkResult] = []
        self.environment = environment.describe()
        self.directory = ROOT / "reports" / datetime.now().strftime("%Y%m%d-%H%M%S-%f")

    def add(self, row: BenchmarkResult):
        if not self.rows:
            self.directory.mkdir(parents=True)
            (self.directory / "environment.jsonc").write_text(jsonc.dumps(self.environment), encoding="utf-8")
            print(self.directory / "report.md", flush=True)
        self.rows.append(row)
        (self.directory / "results.jsonc").write_text(jsonc.dumps(self.rows), encoding="utf-8")
        (self.directory / "report.md").write_text(markdown.render(self.environment, self.rows))
