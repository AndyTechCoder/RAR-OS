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


def raster(ppm,width,minimum=85):
    header = f"P6\n{width} 480\n255\n".encode()
    require(ppm.startswith(header) and len(ppm) == len(header)+width*480*3, "PPM geometry")
    data = ppm[len(header):]
    samples = {data[n:n+3] for n in range(0,len(data),3*13)}
    require(len(samples) > minimum, "insufficient picture detail")
    return data


def workspace(boot, events, token, directory, source):
    require(len(boot["frames"]) == 3, "frames")
    expected = ["RAR-LAB:TOUCH","RAR-LAB:COMPOSE",f"RAR-VIEW:{token},1,2,1,32,32,17,1,320",
                "RAR-LAB:COMPACT","RAR-LAB:POINTER","RAR-LAB:KEYS",
                f"RAR-VIEW:{token},1,2,1,35,35,17,2,640","RAR-LAB:WIDE",
                f"RAR-VIEW:{token},1,2,1,35,35,17,3,320","RAR-LAB:RESUME"]
    timing_end = -2
    idle_ticks = None
    if source != "1f3d731089c98f799d15c11d6729938c30773f96":
        expected = [f"RAR-LAB:VOLUME-{i}" for i in range(4)] + expected
        timing_end = -3
        idle = re.fullmatch(r"RAR-IDLE:(\d+),(\d+)", events[-2])
        require(idle is not None, "idle")
        idle_ticks, waited = map(int,idle.groups())
        require(0 < idle_ticks <= waited and 10 <= waited <= 100, "idle hardware timer")
    require(events[events.index("RAR-APP:IPC-OK")+1:timing_end] == expected, "input or state")
    metrics = re.fullmatch(r"RAR-PAINT:(\d+),(\d+),(\d+),(\d+),(\d+)", events[timing_end])
    require(metrics is not None, "metrics")
    launch, first, redraw, edit, memory = map(int,metrics.groups())
    require(launch >= first and redraw >= first and 640*480*4 <= memory <= 2097152, "painter")
    require(boot["disk"] != sha(bytes(8388608)), "workspace never saved")
    ppms = [base64.b64decode(v, validate=True) for v in boot["frames"]]
    before, wide, after = [raster(p,w) for p,w in zip(ppms,(320,640,320),strict=True)]
    # Only the first text line should have changed after keyboard entry.
    lines = [i for i in range(480) if before[i*960:(i+1)*960]!=after[i*960:(i+1)*960]]
    require(len(lines)>=8 and 186 <= min(lines) <= max(lines) <= 219, "resume damage")
    for data, width, x,y in [(before,320,20,98),(wide,640,216,131),(after,320,20,98)]:
        def rgb(i,j):
            a = (j*width+i)*3
            return data[a:a+3]
        require(rgb(x+12,y+5)[0] > 193 and rgb(x+12,y+65)[0] < 128, "cover absent")
        require(rgb(x+1,y-5) == bytes.fromhex("fffefa"), "surface")
        require(sum(1 for j in range(y-40,y-5) for i in range(x,x+130)
                    if rgb(i,j)[0]<70) > 222, "document title")
    # Independent host raster run, when supplied. No host paths in guest I/O.
    reference = directory / "reference.ppm"
    if reference.is_file():
        with reference.open("rb") as f:
            for image in ppms:
                require(f.read(len(image)) == image, "scanout differs from host raster")
    return dict(launch_ticks=launch, first_paint_ticks=first, largest_redraw_ticks=redraw,
                edit_ticks=edit, scratch_bytes=memory, changed_rows=[min(lines),max(lines)],
                compared=reference.is_file(), **({"idle_ticks":idle_ticks} if idle_ticks else {}))


def session(run,boot,events,episodes):
    after = events[events.index("RAR-APP:IPC-OK")+1:-1]
    require(after[:4] == [f"RAR-LAB:VOLUME-{i}" for i in range(4)],"volume handshake")
    require("RAR-WORK:REFUSED" not in events, "user action refused")
    identity = re.fullmatch(r"RAR-WORK:SNAPSHOT=([a-f0-9]{64})",after[-1])
    require(identity is not None, "no snapshot")
    require(boot["disk"] != sha(bytes(8388608)), "missing session disk")
    if episodes:
        first = episodes[0]
        require(first["disk"] == boot["disk"] and first["events"][-2]==after[-1],
                "state changed on reopen")
        require(not boot["frames"] and after[4:-1]==["RAR-WORK:LOGBOOK="+run["nonce"]],
                "fresh boot did not recover user input")
        return {"reopened": True}
    require(after[4:-2]==["RAR-LAB:NEXT"]*39, "missing input")
    result = re.fullmatch(r"RAR-WORK:SESSION=39,(\d+),(\d+),(\d+)",after[-2])
    require(result is not None, "session counters")
    commits,saves,worst = map(int,result.groups())
    require(commits>=4 and 0<saves<commits, "save behavior")
    require(len(boot["frames"]) == 6, "session capture count")
    dimensions = (320,320,320,640,640,320)
    data = [raster(base64.b64decode(v,validate=True),w,12)
            for v,w in zip(boot["frames"],dimensions,strict=True)]
    require(len(set(map(sha,data)))==6, "duplicate frame")
    for image in data[:3]:
        require(image.count(bytes.fromhex("fffefa")) > 13000, "light surface")
    for image in data[3:]:
        require(image.count(bytes.fromhex("152128")) > 13000, "dark surface")
    return dict(commits=commits,autosaves=saves,max_event_ticks=worst,
                physical_widths=dimensions)



def paired(run, boot, events, episodes):
    i = len(episodes)
    token = run["nonce"]
    note = f"North pier walk\nRoute  {token}\nMeet by the jetty at nine.\nBring a flask and the red map.\n\nTide samples\n"
    note += "".join(f"Point {j:03}  Tide {120 + ((j*37 + int(token,16)%93)%189):03} cm\n"
                    for j in range(512))
    contents = note.encode()
    proof = f"RAR-LINK:FILE={token},{len(contents)},{sha(contents)}"
    body = events[events.index("RAR-APP:IPC-OK")+1:-1]
    require(body[:4] == [f"RAR-LAB:VOLUME-{n}" for n in range(4)], "pair volume")
    require(boot["disk"] != sha(bytes(8388608)), "empty paired disk")
    if i == 2:
        require(not boot["frames"] and body[4:] == [proof, "RAR-LINK:REOPENED"]
                and boot["disk"] == episodes[1]["disk"], "fresh receiving volume")
        require("-netdev" not in boot["argv"], "network on reader")
        return dict(reopened=True,arch=run["peer"])
    require(body[4:21] == ["RAR-LINK:PREPARED"] + ["RAR-LAB:SEED"]*16, "pair enrollment")
    require(body[-2:] == [proof, "RAR-LAB:SHARED"], "delivery")
    changes = body[21:-3]
    require(changes.count("RAR-LINK:COMMITTED") == i, "unexpected commit count")
    if i:
        require(changes.index("RAR-LINK:COMMITTED") > changes.index("RAR-LINK:STAGE=7")
                and changes.index("RAR-LINK:COMMITTED") < changes.index("RAR-LINK:STAGE=9"),
                "commit ordering")
        changes.remove("RAR-LINK:COMMITTED")
    stages = [int(s[-1]) for s in changes if re.fullmatch("RAR-LINK:STAGE=[0-9]",s)]
    require(len(stages)==len(changes) and sorted(set(stages))==stages and stages[-1:]==[9]
            and set([5,6,7,9] if i else range(8)) <= set(stages), "wire progress")
    match = re.fullmatch("RAR-LINK:RECEIPT="+run["second"]+",([0-9]+(?:,[0-9]+){7})",body[-3])
    require(match is not None, "authenticated receipt")
    elapsed,tx,rx,dropped,records,retries,disorder,dups = map(int,match[1].split(","))
    require(0<elapsed<6000 and 0<tx<=2048 and 0<rx<=2048 and dropped<64 and records>=4,
            "link budget")
    isa = run["peer"] if i else run["arch"]
    model = "virtio-net-device" if isa == "arm64" else "ne2k_isa"
    mac = f"02:52:41:52:07:0{i+1}"
    nic = dict(mac=mac,netdev="rar-net",realized=True,bootindex=-1)
    if isa == "x86_64":
        nic.update(iobase=768,irq=5)
    args = boot["argv"]
    require(boot["inventory"] is True and boot["nic"] == nic and args.count("-netdev")==1
            and args.count("-nic")==1 and args[args.index("-nic")+1]=="none"
            and args[-5:-3]==["-S","-netdev"] and args[-2]=="-device"
            and args[-1] == model+",id=rar-nic"+(",iobase=768,irq=5" if isa=="x86_64" else "")
                          +",mac="+mac+",netdev=rar-net,bootindex=-1", "pair inventory")
    descriptor = re.fullmatch("socket,id=rar-net,fd=([1-9][0-9]{0,3})",args[-3])
    require(descriptor is not None and 3 <= int(descriptor[1]) <= 4095, "private backend")
    require(boot["network"] == (f"rar-nic: index=0,type=nic,model={model},macaddr={mac}\n"
            f" \\ rar-net: index=0,type=socket,socket: fd={descriptor[1]} unix\n"), "inventory data")
    require(len(boot["frames"]) == 1, "pair display")
    data = raster(base64.b64decode(boot["frames"][0],validate=True),320,12)
    require(data.count(bytes.fromhex("006e65"))>5000 and data.count(bytes.fromhex("fffefa"))>18000,
            "missing notification or surface")
    if not i:
        trace = boot["wire"]
        require(0 < boot["resident_kib"] < 1700*1024, "resident memory cap")
        require(trace["lost"]==trace["duplicate"]==1 and trace["recovered"]>0 and trace["later"]>0
                and retries>0 and re.fullmatch("[0-9a-f]{64}",trace["sha256"]), "missing recovery")
        for j,counts in enumerate(trace["packets"]):
            require(counts["arp"]>=1 and counts["dhcp"]>=2 and counts["dns"]>=2
                    and counts["echo"]>=1 and counts["tcp"]>=5 and sum(counts.values())==trace["frames"][j]
                    and trace["octets"][j] <= 2097152, "protocol evidence")
        require(trace["octets"][0] > len(contents), "missing upload")
        additions = dict(arch=run["arch"],wire=trace,peak_kib=boot["resident_kib"])
    else:
        trace = episodes[0]["connection"]["wire"]
        require(boot["disk"] != episodes[0]["disk"] and episodes[0]["frames"][0] !=
                sha(base64.b64decode(boot["frames"][0],validate=True)), "distinct roles")
        require(disorder>0, "reordering")
        additions = dict(arch=run["peer"])
    require(trace["frames"][i]==tx and rx<=trace["frames"][1-i]+1, "guest/relay counters")
    return dict(elapsed_ticks=elapsed,tx=tx,rx=rx,discarded=dropped,records=records,retries=retries,
                out_of_order=disorder,duplicates=dups,document_sha256=sha(contents),**additions)


def verify(directory):
    run = json.loads((directory / "run.json").read_bytes())
    require(run["passed"] is True, "failed run")
    require(run["images"] == json.loads(Path(__file__).with_name("images.json").read_bytes()), "images")
    records = run["records"]
    pair = run["scenario"] == "pair"
    phases = ["build-a", "build-b"] + (["peer-a", "peer-b"] if pair else []) + ["launch"]
    require([r["phase"] for r in records] == phases, "phases")
    require(len(set(record["id"] for record in records)) == len(records), "reused container")
    for record in records:
        require(record["exit"] == record["client"] == 0 and not record["oom"], "exit")
        out = (directory / (record["phase"] + ".out")).read_bytes()
        require(sha(out) == record["output"], "output hash")
        log = (directory / (record["phase"] + ".log")).read_text()
        kind = "launch" if record["phase"]=="launch" else "build"
        require(log.startswith("RAR-LAB:verified " + json.dumps(run["images"][kind]["tools"],
                                                               sort_keys=True) + "\n"), "identity")
    a,b,launch = records[0],records[1],records[-1]
    require(a["input"] == b["input"] and a["program"] == b["program"]
            and a["output"] == b["output"], "reproduction")
    summary = {}
    if pair:
        c,d = records[2:4]
        require(c["input"] == d["input"] == a["input"] and c["program"] == d["program"]
                and c["program"] != a["program"] and c["output"] == d["output"], "peer reproduction")
        require({run["arch"],run["peer"]}=={"arm64","x86_64"} and run["volume"]!=run["other_volume"]
                and len({run["nonce"],run["second"],run["third"]})==3, "separation")
        payload = (directory/"build-a.out").read_bytes() + (directory/"peer-a.out").read_bytes()
        require(launch["input"] == sha(payload), "paired launch input")
        summary.update(peer_build_sha256=c["output"],peer_build_count=2,peer=run["peer"])
    else:
        require(a["output"] == launch["input"], "launch input")
    boots = json.loads(out)
    tokens = [run["nonce"]]
    if pair or run["scenario"] in ("persistence","session"):
        tokens.append(run["second"])
    if pair:
        tokens.append(run["third"])
    require(len(boots) == len(tokens), "count")
    episodes = []
    for boot, token in zip(boots,tokens,strict=True):
        require(boot["complete"] is True and boot["status"] == 0, "guest")
        serial = base64.b64decode(boot["serial"], validate=True)
        events = transcript(serial, run["peer"] if pair and episodes else run["arch"], token)
        extra = {}
        if pair:
            extra["connection"] = paired(run,boot,events,episodes)
        if run["scenario"] == "workspace":
            extra["presentation"] = workspace(boot,events,token,directory,run["source"])
        if run["scenario"] == "session":
            extra["application"] = session(run,boot,events,episodes)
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
                             frames=[sha(base64.b64decode(v, validate=True)) for v in boot["frames"]], **extra))
    return dict(source=run["source"], controller=run["controller"], arch=run["arch"],
                scenario=run["scenario"], runner=run["os"], docker=run["docker"],
                build_sha256=a["output"], build_count=2, launch_sha256=launch["output"],
                images={k:v["id"] for k,v in run["images"].items()}, episodes=episodes, **summary)


if __name__ == "__main__":
    print(json.dumps([verify(Path(name)) for name in sys.argv[1:]], indent=2))
