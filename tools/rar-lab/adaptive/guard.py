"""Common entry for both cloud containers. Executed before reading stdin."""
import hashlib
import json
import os
import resource
import subprocess
import sys
from pathlib import Path


def check(ok, why):
    if not ok:
        raise ValueError(why)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def guard(tools):
    check(os.getuid() == os.getgid() == 65532, "non-root")
    check(os.uname().sysname == "Linux", "Linux")
    check(os.getcwd() == "/tmp", "workdir")
    check(set(os.listdir("/sys/class/net")) == {"lo"}, "network isolation")
    check(os.sched_getaffinity(0) == {0, 1}, "affinity")
    for kind, maximum in ((resource.RLIMIT_AS, 2147483648), (resource.RLIMIT_NPROC, 128),
                          (resource.RLIMIT_CPU, 90), (resource.RLIMIT_FSIZE, 33554432)):
        check(resource.getrlimit(kind) == (maximum, maximum), "resource limit")
    status = dict(line.split(":", 1) for line in Path("/proc/self/status").read_text().splitlines())
    for key in ("CapEff", "CapPrm", "CapBnd", "CapInh", "CapAmb"):
        check(int(status[key], 16) == 0, "capability")
    check(status["Seccomp"].strip() == "2" and status["NoNewPrivs"].strip() == "1", "sandbox")
    check(os.statvfs("/").f_flag & os.ST_RDONLY, "writable root")
    tmp = os.statvfs("/tmp")
    check(0 < tmp.f_blocks * tmp.f_frsize <= 268435456, "scratch bound")
    for path, expected in tools.items():
        check(digest(Path(path).read_bytes()) == expected, "tool identity " + path)
    print("RAR-LAB:verified", json.dumps(tools, sort_keys=True), file=sys.stderr, flush=True)
