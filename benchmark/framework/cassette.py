"""Manage one measurement point through the standard daemon CLI."""
from contextlib import contextmanager
from dataclasses import dataclass
import re
import subprocess
from time import monotonic

from . import ROOT


@dataclass(frozen=True)
class CassetteProcess:
    pid: int
    url: str
    startup_sec: float

    @staticmethod
    def command(*args):
        try:
            return subprocess.check_output(
                ["./target/release/agent-cassette", *args], cwd=ROOT.parent, text=True
            )
        except subprocess.CalledProcessError as error:
            # The native CLI already printed the reason to stderr.
            raise SystemExit(error.returncode) from None

    @classmethod
    @contextmanager
    def start(cls):
        # The CLI holds the instance lock and waits for the gateway to be ready.
        started = monotonic()
        cls.command("-d", "-c", "config.toml")
        try:
            startup = monotonic() - started
            status = cls.command("status")
            pid = int(re.search(r"running \(pid (\d+)\)", status)[1])
            url = next(line[5:] for line in status.splitlines() if line.startswith("URL: "))
            yield cls(pid, url, startup)
        finally:
            cls.command("stop")
