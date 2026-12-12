"""Recheck retained development records and emit a small, shareable summary."""
import base64
import hashlib
import json
from pathlib import Path
import re
import sys


def require(ok, why):
    if not ok:
        raise ValueError(why)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def transcript(serial, arch, nonce):
    require(re.fullmatch(r"[a-f0-9]{8}", nonce), "nonce")
    events = [line for line in serial.decode("ascii").splitlines() if line.startswith("RAR-")]
    prefix = {
        "arm64": ["RAR-BOOT:AARCH64", "RAR-ADAPTIVE:ARM64"],
        "x86_64": ["RAR-BOOT:UEFI", "RAR-KERNEL:ENTRY", "RAR-MEMORY:READY", "RAR-ALLOCATOR:READY",
                   "RAR-INTERRUPTS:READY", "RAR-TIMER:READY", "RAR-FOUNDATION-READY", "RAR-ADAPTIVE:X86-64"]
    }[arch]
    expected = prefix + ["RAR-ISOLATION:STACK-GUARD", "RAR-LAB:READY", "RAR-CHALLENGE:" + nonce,
                         "RAR-APP:IPC-OK"]
    require(events[:len(expected)] == expected and events[-1:] == ["RAR-LAB:COMPLETE"], "boot sequence")
    require(b"RAR-PANIC:" not in serial, "panic")
    return events


def verify(directory):
    run = json.loads((directory / "run.json").read_bytes())
    require(run["passed"] is True, "failed run")
    require(run["images"] == json.loads(Path(__file__).with_name("images.json").read_bytes()), "images")
    records = run["records"]
    require([r["phase"] for r in records] == ["build-a", "build-b", "launch"], "phases")
    for record in records:
        require(record["exit"] == record["client"] == 0 and not record["oom"], "exit")
        out = (directory / (record["phase"] + ".out")).read_bytes()
        require(sha(out) == record["output"], "output hash")
        log = (directory / (record["phase"] + ".log")).read_text()
        kind = record["phase"].split("-")[0]
        require(log.startswith("RAR-LAB:verified " + json.dumps(run["images"][kind]["tools"],
                                                               sort_keys=True) + "\n"), "identity")
    a,b,launch = records
    require(a["id"] != b["id"] and a["input"] == b["input"] and a["program"] == b["program"]
            and a["output"] == b["output"] == launch["input"], "reproduction")
    boots = json.loads(out)
    require(len(boots) == (2 if run["scenario"] == "persistence" else 1), "count")
    episodes = []
    for boot, token in zip(boots, (run["nonce"], run["second"])):
        require(boot["complete"] is True and boot["status"] == 0, "guest")
        serial = base64.b64decode(boot["serial"], validate=True)
        events = transcript(serial, run["arch"], token)
        if run["scenario"] == "boot":
            require(events[-2] == "RAR-APP:IPC-OK" and not boot["frames"], "unexpected boot events")
        if run["scenario"] == "persistence":
            expected = [f"RAR-LAB:VOLUME-{i}" for i in range(4)]
            if not episodes:
                expected += ["RAR-DATA:COMMIT-1"]
                if run["source"] != "bec49aed997d96b16f673282b88d7e760521f536":
                    expected += ["RAR-DATA:AUTOSAVED"]
                    times = boot["elapsed_ms"]
                    require(len(times) == 6 and 650 <= times[-1] - times[-2] <= 10000,
                            "timed autosave")
                expected += ["RAR-DATA:COMMIT-2"]
            else:
                expected += ["RAR-DATA:PRIOR=" + run["nonce"]]
                require(boot["disk"] == episodes[0]["disk"], "readback modified disk")
            require(events[events.index("RAR-APP:IPC-OK")+1:-1] == expected, "volume proof")
            require(boot["disk"] != sha(bytes(8388608)), "blank disk")
        episodes.append(dict(events=events, elapsed_ms=boot["elapsed_ms"], disk=boot["disk"],
                             serial_sha256=sha(serial), status=boot["status"],
                             frames=[sha(base64.b64decode(v, validate=True)) for v in boot["frames"]]))
    return dict(source=run["source"], controller=run["controller"], arch=run["arch"],
                scenario=run["scenario"], runner=run["os"], docker=run["docker"],
                build_sha256=a["output"], build_count=2, launch_sha256=launch["output"],
                images={k:v["id"] for k,v in run["images"].items()}, episodes=episodes)


if __name__ == "__main__":
    print(json.dumps([verify(Path(name)) for name in sys.argv[1:]], indent=2))
