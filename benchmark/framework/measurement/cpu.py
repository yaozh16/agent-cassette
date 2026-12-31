"""Process CPU consumed by all threads, including kernel time."""
import os
from pathlib import Path


def seconds(pid: int) -> float:
    # comm may contain whitespace. Fields after ')' start at field 3.
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")
