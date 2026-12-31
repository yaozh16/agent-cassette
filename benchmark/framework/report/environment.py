"""Record the host and source revision once for the entire run."""
from datetime import datetime
import os
from shutil import which
import platform
import subprocess

from .. import ROOT
from .contracts import Environment


def describe() -> Environment:
    model = platform.machine()
    if which("lscpu"):
        info = subprocess.run(["lscpu", "-p=MODELNAME"], capture_output=True, text=True)
        model = next((s for s in info.stdout.splitlines() if not s.startswith("#")), model)
    return Environment(
        started_at=datetime.now().astimezone().isoformat(),
        commit=subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=ROOT.parent, text=True
        ).strip(),
        system=platform.platform(),
        cpu=model,
        logical_cores=os.cpu_count(),
        memory_mib=os.sysconf("SC_PHYS_PAGES") * os.sysconf("SC_PAGE_SIZE") / 2**20,
        cpu_ticks_per_sec=os.sysconf("SC_CLK_TCK"),
        python=platform.python_version(),
    )
