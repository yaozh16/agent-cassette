"""Read resident memory and the process lifetime high-water mark."""
from pathlib import Path

from .contracts import ResidentMemory


def resident(pid: int) -> ResidentMemory:
    values = {}
    for line in Path(f"/proc/{pid}/status").read_text().splitlines():
        if line.startswith(("VmRSS:", "VmHWM:")):
            key, value, _ = line.split()
            values[key] = int(value) / 1024
    return ResidentMemory(values["VmRSS:"], values["VmHWM:"])
