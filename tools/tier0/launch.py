"""Run a program as the constrained test configuration (ADR-0061, Phase 22).

The program runs inside a Windows Job Object: memory for the whole job (the program and everything it starts,
WebView2's processes included) capped, the CPUs it may run on limited, and, with --slow, each of them throttled.
Hardware decode is switched off (SINEPHILE_HARDWARE_DECODE=off, which the app honours). The app reads its own limits
(sinephile_tiers::within), so it sees the machine it is being tested as: Tier 0.

Windows 11 Home has no Hyper-V, so a virtual machine is not on offer; a job is the next hardest constraint, and it
constrains exactly the processes measured. What it cannot do: take memory away from Windows itself, as a real 4 GB
machine's own Windows does, or slow the disk. ADR-0061 records both.

Usage:
    python tools/tier0/launch.py [--memory-gb 4] [--cores 2] [--slow 50] [--hardware-decode] -- program [args...]

Exit code: the program's. Python standard library only (ADR-0012).
"""

import argparse
import ctypes
import ctypes.wintypes as w
import os
import subprocess
import sys

JOB_OBJECT_LIMIT_AFFINITY = 0x00000010
JOB_OBJECT_LIMIT_JOB_MEMORY = 0x00000200
JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE = 0x00002000
JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS = 9
JOB_OBJECT_CPU_RATE_CONTROL_INFORMATION_CLASS = 15
JOB_OBJECT_CPU_RATE_CONTROL_ENABLE = 0x1
JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP = 0x4


class IO_COUNTERS(ctypes.Structure):
    _fields_ = [
        (name, ctypes.c_ulonglong)
        for name in (
            "ReadOperationCount",
            "WriteOperationCount",
            "OtherOperationCount",
            "ReadTransferCount",
            "WriteTransferCount",
            "OtherTransferCount",
        )
    ]


class JOBOBJECT_BASIC_LIMIT_INFORMATION(ctypes.Structure):
    _fields_ = [
        ("PerProcessUserTimeLimit", ctypes.c_longlong),
        ("PerJobUserTimeLimit", ctypes.c_longlong),
        ("LimitFlags", w.DWORD),
        ("MinimumWorkingSetSize", ctypes.c_size_t),
        ("MaximumWorkingSetSize", ctypes.c_size_t),
        ("ActiveProcessLimit", w.DWORD),
        ("Affinity", ctypes.c_size_t),
        ("PriorityClass", w.DWORD),
        ("SchedulingClass", w.DWORD),
    ]


class JOBOBJECT_EXTENDED_LIMIT_INFORMATION(ctypes.Structure):
    _fields_ = [
        ("BasicLimitInformation", JOBOBJECT_BASIC_LIMIT_INFORMATION),
        ("IoInfo", IO_COUNTERS),
        ("ProcessMemoryLimit", ctypes.c_size_t),
        ("JobMemoryLimit", ctypes.c_size_t),
        ("PeakProcessMemoryUsed", ctypes.c_size_t),
        ("PeakJobMemoryUsed", ctypes.c_size_t),
    ]


class JOBOBJECT_CPU_RATE_CONTROL_INFORMATION(ctypes.Structure):
    _fields_ = [("ControlFlags", w.DWORD), ("CpuRate", w.DWORD)]


def affinity_mask(cores: int) -> int:
    """The first `cores` CPUs the system has."""
    return (1 << cores) - 1


def cpu_rate(cores: int, percent: int, system_cpus: int) -> int:
    """A hard cap in Windows' units (1/100 of a percent of the WHOLE machine): `cores` CPUs at `percent` each."""
    return max(1, min(10_000, round(cores * percent * 100 / system_cpus)))


def constrain(memory_gb: float, cores: int, slow: int | None) -> object:
    """Put this process in a new job with the limits; everything it starts afterwards inherits them."""
    k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    k32.CreateJobObjectW.restype = w.HANDLE
    k32.GetCurrentProcess.restype = w.HANDLE
    job = k32.CreateJobObjectW(None, None)
    if not job:
        raise OSError(ctypes.get_last_error(), "CreateJobObjectW")
    info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION()
    info.BasicLimitInformation.LimitFlags = (
        JOB_OBJECT_LIMIT_AFFINITY | JOB_OBJECT_LIMIT_JOB_MEMORY | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    )
    info.BasicLimitInformation.Affinity = affinity_mask(cores)
    info.JobMemoryLimit = int(memory_gb * 1024**3)
    if not k32.SetInformationJobObject(
        w.HANDLE(job), JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS, ctypes.byref(info), ctypes.sizeof(info)
    ):
        raise OSError(ctypes.get_last_error(), "SetInformationJobObject (limits)")
    if slow is not None:
        rate = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION()
        rate.ControlFlags = JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP
        rate.CpuRate = cpu_rate(cores, slow, os.cpu_count() or cores)
        if not k32.SetInformationJobObject(
            w.HANDLE(job), JOB_OBJECT_CPU_RATE_CONTROL_INFORMATION_CLASS, ctypes.byref(rate), ctypes.sizeof(rate)
        ):
            raise OSError(ctypes.get_last_error(), "SetInformationJobObject (CPU rate)")
    if not k32.AssignProcessToJobObject(w.HANDLE(job), w.HANDLE(k32.GetCurrentProcess())):
        raise OSError(ctypes.get_last_error(), "AssignProcessToJobObject")
    return job  # kept open for the run: closing it kills the job


def selftest() -> int:
    """The arithmetic, checked: a mask of the first CPUs, and the hard cap in Windows' units of the whole machine."""
    assert affinity_mask(2) == 0b11
    assert affinity_mask(4) == 0b1111
    assert cpu_rate(2, 50, 24) == 417, cpu_rate(2, 50, 24)  # one CPU's worth of 24: 4.17%
    assert cpu_rate(2, 100, 2) == 10_000
    assert cpu_rate(1, 1, 64) == 2
    print("launch.py: selftest passed")
    return 0


def main(argv: list[str]) -> int:
    if argv == ["--selftest"]:
        return selftest()
    if "--" not in argv:
        print(__doc__)
        return 2
    split = argv.index("--")
    parser = argparse.ArgumentParser(prog="launch.py")
    parser.add_argument("--memory-gb", type=float, default=4.0)
    parser.add_argument("--cores", type=int, default=2)
    parser.add_argument("--slow", type=int, default=None, help="each CPU throttled to this percent")
    parser.add_argument("--hardware-decode", action="store_true", help="leave hardware decode on")
    opts = parser.parse_args(argv[:split])
    program = argv[split + 1 :]
    if not program:
        print("launch.py: no program after --")
        return 2
    # CreateProcess does not search a relative path given with forward slashes: name the file outright.
    if os.path.exists(program[0]):
        program[0] = os.path.abspath(program[0])
    job = constrain(opts.memory_gb, opts.cores, opts.slow)
    env = dict(os.environ)
    if not opts.hardware_decode:
        env["SINEPHILE_HARDWARE_DECODE"] = "off"
    slow = f", each throttled to {opts.slow}%" if opts.slow is not None else ""
    print(
        f"tier0: {opts.memory_gb:g} GB for the whole job, {opts.cores} CPUs{slow}, hardware decode "
        f"{'on' if opts.hardware_decode else 'off'}: {' '.join(program)}",
        flush=True,
    )
    code = subprocess.run(program, env=env).returncode
    del job
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
