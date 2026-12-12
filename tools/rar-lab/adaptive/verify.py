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


def boot_identity(boot, expected):
    # All lab loops have a 40 s action deadline. Check the trigger
    # timestamps separately from emulator teardown and log collection.
    require(type(boot) is dict and type(boot.get("episode")) is int
            and boot["episode"] == expected, "wrong episode")
    require(boot.get("complete") is True and type(boot.get("status")) is int
            and boot["status"] == 0, "guest")
    disk = boot.get("disk")
    require(type(disk) is str and re.fullmatch("[0-9a-f]{64}", disk), "disk digest")
    times = boot.get("elapsed_ms")
    require(type(times) is list and 1 <= len(times) <= 600
            and all(type(t) is int and 0 <= t <= 40001 for t in times)
            and times == sorted(times), "trigger clock")


def transcript(serial, arch, nonce):
    require(re.fullmatch(r"[a-f0-9]{8}", nonce), "nonce")
    events = [line for line in serial.decode("ascii").splitlines() if line.startswith("RAR-") or line==">"]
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


def workspace(boot, events, token, directory, source, native_reference=None):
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
    if native_reference is None:
        path = directory / "reference.ppm"
        if path.is_file():
            with path.open("rb") as src:
                native_reference = src.read(2*1024**2+1)
    if native_reference is not None:
        require(len(native_reference) <= 2*1024**2 and native_reference == b"".join(ppms),
                "scanout differs from host raster")
    return dict(launch_ticks=launch, first_paint_ticks=first, largest_redraw_ticks=redraw,
                edit_ticks=edit, scratch_bytes=memory, changed_rows=[min(lines),max(lines)],
                compared=native_reference is not None, **({"idle_ticks":idle_ticks} if idle_ticks else {}))


def recovery(run, boot, events, episodes, reference):
    writer = not episodes
    extra = [f"RAR-LAB:VOLUME-{i}" for i in range(4)]
    if writer:
        extra += ["RAR-RECOVERY:FIRST", "RAR-RECOVERY:SECOND",
                  "RAR-BLOCK:UNCERTAIN", "RAR-RECOVERY:OFFLINE-DRAFT"]
    else:
        extra += ["RAR-DATA:PRIOR="+run["nonce"], "RAR-RECOVERY:READ-ONLY"]
        require(boot["disk"] == episodes[0]["disk"], "reader wrote to damaged media")
    extra.append("RAR-LAB:RECOVERY-VIEW")
    require(events[events.index("RAR-APP:IPC-OK")+1:-1]==extra, "recovery order")
    require(re.fullmatch("[a-f0-9]{64}",boot["disk"]) and boot["disk"] != sha(bytes(8388608)),
            "absent recovery disk")
    times=boot["elapsed_ms"]
    require(len(times)==7 and times==sorted(times) and len(boot["frames"])==1,"recovery steps")
    if writer:
        require(650 <= times[5]-times[4] <= 10000,"interruption did not exercise autosave")
    image=base64.b64decode(boot["frames"][0],validate=True)
    raster(image,320)
    n=len(image)
    require(len(reference)==2*n and image==reference[len(episodes)*n:(len(episodes)+1)*n],
            "draft/read-only frame")
    return dict(version=2, read_only=not writer, draft=writer, compared=True)


def session_reference(run, preview, identity, raw):
    """Canonical host transcript, including the entire physical PPM header."""
    steps = (3, 5, 14, 35, 36, 38)
    require(len(preview) == len(steps) and len(raw) <= 1024, "session reference size")
    expected = [f'SOURCE {run["source"]}', f'NATIVE {run["nonce"]}']
    for step, frame in zip(steps, preview, strict=True):
        expected.append(f"RASTER {step} {sha(frame)}")
    expected.append(f"TREE {identity}")
    require(raw == ("\n".join(expected)+"\n").encode("ascii"), "session screen or tree mismatch")


def session(run,boot,events,episodes,directory,native_reference=None):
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
    report=dict(commits=commits,autosaves=saves,max_event_ticks=worst,
                physical_widths=dimensions)
    older = run["source"] in {
        "163bf1e20e4c0439b70988bbc94cbe74c22d56c8",
        "a392986615274de0d5b0517ba0ae2fa6732adf38",
        "907ea13342083f9653e88dc54de8d652ec98f495",
        "de3e02f4b693689f7a94b9e63e96141d2590dd6e",
    }
    if not older or native_reference is not None:
        if native_reference is None:
            with (directory / "reference.txt").open("rb") as src:
                native_reference = src.read(1025)
        preview = [base64.b64decode(v,validate=True) for v in boot["frames"]]
        session_reference(run, preview, identity[1], native_reference)
        report.update(compared=True, tree_sha256=identity[1])
    return report



def paired_inventory(run,boot,i):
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


def paired_note(run):
    token = run["nonce"]
    note = f"North pier walk\nRoute  {token}\nMeet by the jetty at nine.\nBring a flask and the red map.\n\nTide samples\n"
    note += "".join(f"Point {j:03}  Tide {120 + ((j*37 + int(token,16)%93)%189):03} cm\n"
                    for j in range(512))
    contents = note.encode()
    return contents


def paired(run, boot, events, episodes):
    i = len(episodes)
    token = run["nonce"]
    contents = paired_note(run)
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
    paired_inventory(run,boot,i)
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



FIRST_REVIEW = "b0875443ff91acb2f63eb7a5b016ff72189c9119"
FIRST_RENDERER = "e30ef37923f07b77a07c2f9b6aeef41963c5c1641060f1874f5cdf03f743dc81"
REVIEW_RENDERER = "7a1e895dd91ed20bfac998481cc73ecd7838a38ec0ea96f381d98859952b4b81"


FORWARD_RENDERER="95837a716a8e23fb5254a1fafd9368f0d56a30b91d7b63cfabe0ecc0ce279940"
FORWARDS={"forward":"pair","refuse":"decline","withdraw":"offline"}


def paired_reference(run, raw, renderer):
    """Bind each role to its own explicit scene, order, width and content."""
    require(len(raw)<4096 and raw.endswith(b"\n") and b"\r" not in raw,"paired reference framing")
    scenario=run["scenario"]
    mode=FORWARDS.get(scenario,scenario)
    challenge=run["writer"] if scenario in FORWARDS else run["nonce"]
    rows=iter(raw[:-1].decode("ascii").split("\n"))
    for expected in ("SOURCE "+run["source"],"RENDERER "+renderer,"JOB "+scenario+" "+challenge):
        require(next(rows,None)==expected,"wrong paired reference")
    offer=mode in ("pair","decline","lostreceipt")
    end="notice" if mode=="pair" else "outcome"
    sequence=[[("send",320),(end,320)],[("listen",320)]]
    if scenario in FORWARDS:
        sequence[0][0:int(mode=="offline")]=[("choose",320)]
    if mode!="localtimeout":
        sequence[1].append(("default",640))
    if mode not in ("offline","localtimeout"):
        sequence[1].append(("focused",640))
    if offer:
        sequence[1].extend([("proposal",640),("pointer",640),("compact",320)])
    elif mode=="offertimeout":
        sequence[1].append(("proposal",640))
    sequence[1].append((end,320 if offer or mode=="localtimeout" else 640))
    result=[[],[]]
    for side,stages in enumerate(sequence,1):
        for name,width in stages:
            item=re.fullmatch(f"IMAGE {side} {name} {width} "+r"([0-9a-f]{64})",next(rows,""))
            require(item is not None,"unexpected paired frame")
            result[side-1].append((name,width,item[1]))
    require(next(rows,None) is None,"excess paired reference")
    for views in result:
        require(len({row[2] for row in views})==len(views),"duplicate local frame")
    return result


def transfer_lengths(mode, trace):
    """Outer record sizes in the locally controlled short-note exchange."""
    before,after = trace["before"],trace["after"]
    if mode=="offline":
        require(before is None and after==[], "offline authorization")
        return
    require(mode in ("pair","decline") and type(before) is list and type(after) is list
            and all(type(n) is int for n in before+after)
            and len(before)==3 and 100<=before[0]<=517 and before[1:]==[58,66],
            "preapproval schedule")
    suffix=[194,27,36,24] if mode=="pair" else [24]
    require(after==before+suffix and sum(after)<trace["octets"][0], "postapproval schedule")


def link_summary(mode,trace,forwarding=False):
    """Check both independent budgets and the fixed fault schedule."""
    fields=("arp","dhcp","echo","dns","tcp")
    for field in ("packets","frames","octets","withheld"):
        require(type(trace[field]) is list and len(trace[field])==2,"two link directions")
    require(re.fullmatch("[0-9a-f]{64}",trace["sha256"]),"wire hash")
    committed=mode in ("pair","lostreceipt")
    require(trace["authorized"] is (mode not in ("offline","localtimeout")) and trace["fence"] is committed,
            "misplaced link barrier")
    counters=[trace[k] for k in ("large","lost","duplicate","recovered","later")]
    for i,counts in enumerate(trace["packets"]):
        require(set(counts)==set(fields),"protocol set")
        counters.extend([*counts.values(),trace["frames"][i],trace["octets"][i],trace["withheld"][i]])
    require(all(type(n) is int and n>=0 for n in counters),"invalid wire counter")
    for i,counts in enumerate(trace["packets"]):
        n=trace["frames"][i]
        # Ethernet padding is 60 bytes. A DHCP datagram must include
        # the cookie at offset 244 of the IP body. A large sender TCP
        # segment has at least 900 bytes of data after its headers.
        minimum=60*n+222*counts["dhcp"]+(894*trace["large"] if not i else 0)
        require(n==sum(counts.values()) and n<=2048 and
                minimum<=trace["octets"][i]<=min(n*1514,2*1024*1024) and
                trace["withheld"][i]<=n,"bounded frame accounting")
        if n:
            require(trace["sha256"]!=sha(b""),"nonempty link requires traffic hash")
        if mode in ("offline","localtimeout"):
            require(n==0 and trace["sha256"]==sha(b""),"traffic before authorization")
        elif mode=="silent":
            require(n==counts["dhcp"]==trace["withheld"][i] and
                    (n>=2 if i==0 else n==0),"unresponsive peer")
        else:
            require(counts["arp"]>=1 and counts["dhcp"]>=2 and counts["echo"]>=1
                    and counts["dns"]>=2 and counts["tcp"]>=1,"partial discovery")
    large=trace["large"]
    require(trace["lost"]+trace["later"]+trace["recovered"]<=large<=trace["packets"][0]["tcp"]
            and trace["duplicate"]<=trace["later"],"infeasible frame counts")
    if mode=="lostreceipt":
        require(trace["withheld"][0]==0 and trace["withheld"][1]>=2,"receipt and retry lost")
    elif mode!="silent":
        require(trace["withheld"]==[0,0],"unexpected wire outage")
    if forwarding:
        transfer_lengths(mode,trace)
        require(not any(counters[:5]) and trace["octets"][0]<11880, "unexpected bulk transfer")
    elif committed:
        require(trace["large"]>=3 and trace["lost"]==trace["duplicate"]==1
                and trace["later"]>=1 and trace["recovered"]>=1 and
                trace["octets"][0]>11880,"missing retransmission")
    else:
        require(not any(counters[:5]) and trace["octets"][0]<11880,"body sent without approval")

def validate_stages(mode,i,stages):
    # Progress is sampled after a batch of up to four frames. A listener
    # can process the final ACK and reject the TLS binder in that batch,
    # before publishing Handshake. Its secure failure is mandatory below.
    connecting=[0,5] if i else list(range(6))
    handshake=connecting+[6]
    if mode=="silent":
        valid=([0],)
    elif mode=="unpaired":
        valid=(connecting,handshake) if i else (handshake,)
    elif mode in ("lostreceipt","offertimeout"):
        valid=(handshake+[7],handshake+[7,8])
    else:
        # Closing can also drain before the next notification.
        valid=(handshake+[7,8,9],handshake+[7,9])
    require(stages in valid,"discovery or authenticated progress")

def refused_check(contents, receiver):
    # Reconstruct a test-only observation after authenticated cancellation.
    # There is no receiver document from which to compute a readback hash.
    require(re.fullmatch("[0-9a-f]{8}",receiver) and 1<=len(contents)<=16384,
            "refusal observation")
    msg=(b"RAR-LAB-DECLINE-1"+bytes.fromhex(receiver)+len(contents).to_bytes(4,"big")
         +hashlib.sha256(contents).digest())
    return "RAR-LINK:REFUSED="+sha(msg)


def sharing(run,boot,events,episodes,reference):
    scenario=run["scenario"]
    forwarding=scenario in FORWARDS
    mode=FORWARDS.get(scenario,scenario)
    i=len(episodes)
    contents=("Café "+run["writer"]).encode() if forwarding else paired_note(run)
    require(len(contents)==(14 if forwarding else 11880),"unexpected sample")
    proof=f"RAR-LINK:FILE={len(contents)},{sha(contents)}"
    committed=mode in ("pair","lostreceipt")
    offered=committed or mode in ("decline","offertimeout")
    body=events[events.index("RAR-APP:IPC-OK")+1:-1]
    require(boot["episode"]==i+1+int(forwarding) and boot["disk"]!=sha(bytes(8388608)) and
            re.fullmatch("[0-9a-f]{64}",boot["disk"]),"paired disk")
    require(body[:4]==[f"RAR-LAB:VOLUME-{k}" for k in range(4)],"paired volume challenge")
    if i==2:
        args=boot["argv"]
        expected=[proof,"RAR-LINK:REOPENED"] if committed else ["RAR-LINK:UNCHANGED"]
        require(not boot["frames"] and body[4:]==expected and boot["disk"]==episodes[1]["disk"]
                and "-netdev" not in args and args.count("-nic")==1 and
                args[args.index("-nic")+1]=="none","fresh receiving volume")
        return dict(arch=run["peer"],reopened=True,committed=committed,generation=2+int(committed),
                    document_sha256=sha(contents) if committed else None)
    paired_inventory(run,boot,i)
    report=dict(arch=run["peer"] if i else run["arch"],compared=True,role=i+1,
                captures=[],widths=[],authorized=mode not in ("offline","localtimeout"),committed=bool(i and committed))
    if i==0:
        require(0<boot["resident_kib"]<1700*1024,"resident memory cap")
        link_summary(mode,boot["wire"],forwarding)
        if run["controller"]!=FIRST_REVIEW:
            require(boot["wire"].get("quiescent") is True,"missing stopped relay observation")
        report.update(peak_kib=boot["resident_kib"],wire=boot["wire"])
    else:
        require(boot["disk"]!=episodes[0]["disk"],"volume independence")
    for (name,width,expected),encoded in zip(reference[i],boot["frames"],strict=True):
        frame=base64.b64decode(encoded,validate=True)
        raster(frame,width,12)
        require(sha(frame)==expected,"paired screen mismatch at "+name)
        report["captures"].append(name)
        report["widths"].append(width)

    seq=iter(body[4:])
    def expect(event):
        require(next(seq,None)==event,"missing or misordered "+event)
    local="RAR-LAB:DECISION"
    withdrew=forwarding and i==0 and mode=="offline"
    if forwarding and i==0:
        expect("RAR-LINK:STORAGE-CLOSED")
        expect("RAR-LAB:CHOOSE")
        if not withdrew:
            expect("RAR-LINK:FROM-NOTES")
    if not withdrew:
        expect("RAR-LINK:PREPARED")
        expect("RAR-LAB:LOCAL")
    if forwarding and i==0 and not withdrew:
        expect("RAR-LINK:STALE")
        expect(local)
    if i and mode!="localtimeout":
        expect(local)
        expect("RAR-LINK:STALE")
        expect(local)
        if mode!="offline":
            expect(local)
    stages=[]
    if mode in ("offline","localtimeout"):
        expect("RAR-LINK:RETIRED")
        expect("RAR-LINK:NOT-SELECTED" if withdrew else
               "RAR-LINK:OFFLINE" if mode=="offline" else "RAR-LINK:INTERRUPTED")
    else:
        expect("RAR-LINK:ALLOWED")
        for _ in range(16):
            expect("RAR-LAB:SEED")
        while True:
            event=next(seq,"")
            if event=="RAR-LINK:RETIRED":
                break
            require(re.fullmatch("RAR-LINK:STAGE=[0-9]",event),"unexpected progress")
            stage=int(event[-1])
            stages.append(stage)
            if i and stage==7 and offered:
                expect("RAR-LAB:OFFER")
                if mode=="offertimeout":
                    continue
                expect("RAR-LINK:STALE")
                for _ in range(3):
                    expect(local)
                if committed:
                    expect("RAR-LINK:ACCEPT")
                    expect("RAR-LINK:COMMITTED")
                    expect("RAR-LAB:FENCE")
                else:
                    expect("RAR-LINK:DECLINE")
        validate_stages(mode,i,stages)
        if mode=="pair":
            receipt=re.fullmatch("RAR-LINK:RECEIPT="+run["second"]+
                                 r",([0-9]+(?:,[0-9]+){7})",next(seq,""))
            require(receipt,"missing authenticated application receipt")
            elapsed,tx,rx,dropped,records,retries,disorder,dups=map(int,receipt[1].split(","))
            trace=episodes[0]["connection"]["wire"] if i else boot["wire"]
            require(0<elapsed<2900 and 0<tx==trace["frames"][i] and
                    0<rx<=trace["frames"][1-i] and dropped<=rx and dropped<64 and records>=4 and
                    (forwarding or (disorder>0 if i else retries>0)),"paired counters")
            report.update(elapsed_ticks=elapsed,tx=tx,rx=rx,discarded=dropped,records=records,
                          retries=retries,out_of_order=disorder,duplicates=dups,document_sha256=sha(contents))
            expect(proof)
        elif mode=="decline":
            expect("RAR-LINK:CANCELLED")
            # The two historical long-note studies predate this observation.
            original=(not forwarding and run["source"] in
                      (FIRST_REVIEW,"53c57d6444c3de913a9e0c2bc30f98ba68fef8a7"))
            if i and not original:
                expect(refused_check(contents,run["second"]))
                report.update(refused_offer_matched=True)
        elif mode=="lostreceipt":
            expect("RAR-LINK:UNCERTAIN")
        elif mode=="offertimeout" and i:
            expect("RAR-LINK:INTERRUPTED")
        else:
            expect("RAR-LINK:FAILED="+("11" if mode=="unpaired" and i else "4"))
    expect("RAR-LAB:SHARED" if mode=="pair" else "RAR-LAB:OUTCOME")
    require(next(seq,None) is None,"excess paired actions")
    elapsed=boot["elapsed_ms"]
    require(len(elapsed)==sum(row.startswith("RAR-LAB:") for row in events)
            and all(type(t) is int and 0<=t<=40000 for t in elapsed) and
            elapsed==sorted(elapsed),"paired lab times")
    if mode=="localtimeout" or (mode=="offertimeout" and i):
        times=[event for event in events if event.startswith("RAR-LAB:")]
        question=times.index("RAR-LAB:LOCAL" if mode=="localtimeout" else "RAR-LAB:OFFER")
        require(elapsed[times.index("RAR-LAB:OUTCOME")]-elapsed[question]>=5000,
                "no measured decision timeout")
    report.update(stages=stages,stale=body.count("RAR-LINK:STALE"),outcome=mode)
    return report


def image_report(directory, name, arch):
    """Confirm both linker reports against the actual embedded user ELFs."""
    import struct
    data = (directory / (name + ".out")).read_bytes()
    logs = (directory / (name + ".log")).read_text().splitlines()
    reports = [entry.split(" ", 2) for entry in logs if entry.startswith("RAR-LAB:elf ")]
    if not reports:  # Older development controllers did not emit these measurements.
        return {}
    require(1 <= len(reports) <= 3, "user image count")
    positions, cursor = [], 0
    while (pos := data.find(b"\x7fELF\x02\x01\x01", cursor)) != -1:
        cursor = pos + 1
        if data[pos+24:pos+32] == (0x400000).to_bytes(8, "little"):
            positions.append(pos)
            require(len(positions) <= 8, "duplicate embedded image")
    require(len(positions) == len(reports), "unexpected embedded program")
    result = {}
    used = set()
    for _, filename, encoded in reports:
        plan = json.loads(encoded)
        require(filename in ("application.elf", "runtime.elf", "calculator.elf") and filename not in result and
                set(plan) == {"file","sha256","mapped","code","constant","mutable"} and
                232 <= plan["file"] <= 2**21, "image report")
        matches = [i for i in positions
                   if sha(data[i:i+plan["file"]]) == plan["sha256"]]
        require(len(matches) == 1 and matches[0] not in used, "image identity")
        start = matches[0]
        used.add(start)
        elf = data[start:start+plan["file"]]
        require(len(elf) == plan["file"] and
                all(i <= start or i >= start+len(elf) for i in positions), "image bytes")
        require(struct.unpack_from("<HHI",elf,16) == (2,183 if arch=="arm64" else 62,1) and
                struct.unpack_from("<Q",elf,32)[0] == 64 and
                struct.unpack_from("<HHH",elf,52) == (64,56,3), "ELF header")
        end = 0x400000
        for i,(area,mode) in enumerate([("code",5),("constant",4),("mutable",6)]):
            typ,flags,at,base,phys,size,span,align=struct.unpack_from("<II6Q",elf,64+i*56)
            require((typ,flags,base,phys,align) == (1,mode,end,end,4096)
                    and at%4096 == 0 and at+size <= len(elf) and size <= span and
                    (mode!=5 or size==span) and span > 0 and
                    ((span+4095)&-4096) == plan[area], "ELF segment")
            end += plan[area]
        require(end <= 0x600000 and plan["mapped"] == end-0x400000, "user image")
        result[filename] = plan
    return result


def host_measurements(data, run):
    """A single checked result for this exact pair of public tokens."""
    require(0 < len(data) <= 4096 and data.endswith(b"\n") and b"\r" not in data,
            "replay size or framing")
    lines = data[:-1].decode("ascii").split("\n")
    cpu = run["scenario"].split("_")[1]
    require(lines[:2] == ["SOURCE " + run["source"], f'JOB {cpu},{run["nonce"]},{run["second"]}'],
            "replay source or challenges")
    result = {1:{},2:{}}
    for line in lines[2:]:
        rects = re.fullmatch(r"DAMAGE ([12]) ([0-9]+(?:,[0-9]+){4})",line)
        if rects:
            episode = result[int(rects[1])]
            require("damage" not in episode, "duplicate damage")
            episode["damage"] = tuple(map(int,rects[2].split(",")))
            continue
        value = re.fullmatch(r"(RASTER|MODEL) ([12]) (?:([a-z]+) )?([0-9a-f]{64})",line)
        require(value, "replay output")
        category, number, label, digest = value.groups()
        require((label is None)==(category=="MODEL") and label not in ("model","damage"), "replay label")
        label = label or "model"
        episode = result[int(number)]
        require(label not in episode,"repeated comparison")
        episode[label] = digest
    return result


def pack_states(episode, pages, launches):
    expected = [
        [(4, "I", 1, 1), (7, "I", 3, 1), (27, "O", 3, 4), (34, "o", 3, 5)],
        [(5, "o", 1, 5), (9, "o", 3, 5), (24, "O", 3, 7), (32, "o", 3, 8)],
    ]
    require([(r["step"],r["code"],r["rights"],r["revision"]) for r in launches]
            == expected[episode-1], "incorrect checklist launch or revision")
    require(pages == ("..??I.?IIIIIIIII-II!IIIIII^OOO..??o.",
                      "..???o.??oooooooooooo..?OOOO..??o.")[episode-1],
            "incorrect checklist decision")


def look_states(episode, pages, launches):
    expected = [[(3,"A",1), (31,"a",1)], [(4,"a",1), (15,"A",1)]]
    require([(r["step"],r["code"],r["rights"]) for r in launches] == expected[episode-1],
            "incorrect location launch")
    require(pages == ("..?A@@A@A@@@A@@@@@@@@@@@@AAA.??a@@a@@a.", "..??a@@aaa@aa.?A@@A.")[episode-1],
            "incorrect location decision")


def send_states(episode, pages, launches):
    expected = [[(2, "C", 3), (7, "K", 3)], [(7, "k", 3)]]
    require([(row["step"], row["code"], row["rights"]) for row in launches] == expected[episode-1],
            "incorrect handoff launch")
    require(pages == (".?CCCC^KKKK[]K[[]]]]]]]++K.NNN.", ".NNN.??kkkkkkk[]++k.NN.")[episode-1],
            "incorrect handoff decision")


def postcard_states(episode, pages, launches):
    expected = [[(3,"M",3),(26,"m",3),(518,"Q",3)],
                [(3,"Q",3),(11,"l",1),(22,"l",3),(32,"Q",3)]]
    require([(row["step"],row["code"],row["rights"]) for row in launches] == expected[episode-1],
            "incorrect postcard or grant")
    # The second discard prompt remains open through the undock at step 18.
    discard = [i for i,mark in enumerate(pages) if mark=="!"]
    require(discard == ([],[14,17,18])[episode-1], "discard decisions")


DEVICE_APPS = ("keys_arm64","keys_x64","type_arm64","type_x64")


def device_counts(kind, episode, measurements, raw, active):
    # Independent expectations. Include the pressed but unreleased mouse
    # at disconnect and a release that returned to its original target.
    wanted = {("keys",1):(53,32,2,1,2), ("keys",2):(81,38,0,3,5),
              ("type",1):(40,19,1,1,2), ("type",2):(48,22,1,3,4)}
    require((kind,episode) in wanted and len(measurements)==13 and
            all(type(v) is int and v>=0 for v in measurements), "device report")
    n,used,cancel,first,last,ipc,peak,polls,idle,span,middle,p95,worst=measurements
    require((n,used,cancel,first,last)==wanted[kind,episode] and (raw,active)==(n,used),
            "device dispatch totals or storage")
    require(0<ipc<=4096 and 1<=peak<=32 and n+polls+14<=8192 and
            0<idle<=span and 12<=span<3600 and middle<=p95<=worst<3600,
            "device limits or latency")
    return dict(reports=n,actions=used,ignored=n-used,cancelled=cancel,
                first_revision=first,last_revision=last,commits=last-first,ipc=ipc,
                peak_reports=peak,empty_polls=polls,idle_ticks=idle,idle_span=span,
                median_ticks=middle,p95_ticks=p95,max_ticks=worst)


def device_states(kind, episode, actions, names, pages, launches):
    counts = {("keys",1):(63,41), ("keys",2):(94,51),
              ("type",1):(50,28), ("type",2):(60,34)}
    require((len(actions),len(pages))==counts[kind,episode] and len(names)==10, "device action count")
    pack = kind=="keys"
    code = "I" if pack else "C"
    start = ".." if pack else "."
    prefix = start+"?"*episode
    suffix = "." if episode==1 else ".?"+code+"."
    main = code if episode==1 else code.lower()
    require(pages==prefix+main*(len(pages)-len(prefix+suffix))+suffix, "device authority or lifecycle")
    opened = [(code,3,1)] if episode==1 else [(code.lower(),3,3),(code,3,5)]
    require([(row["code"],row["rights"],row["revision"]) for row in launches]==opened,
            "device installation or persisted state")


def optional(run,boot,events,episodes,reference,frames,writer=False):
    episode = len(episodes)+1
    arch = run["scenario"].split("_")[1]
    token = run["nonce"] if episode == 1 else run["second"]
    routes = run["scenario"] in ("routes_arm64", "routes_x64")
    cards = run["scenario"] in ("cards_arm64", "cards_x64")
    pack = run["scenario"] in ("pack_arm64","pack_x64")
    look = run["scenario"] in ("look_arm64","look_x64")
    sends = run["scenario"] in ("send_arm64", "send_x64")
    devices = run["scenario"] in DEVICE_APPS
    raw = active = 0
    device = None
    if devices:
        kind = run["scenario"].split("_")[0]
        actions,names,pages,opens = frames(kind,token.encode(),episode)
    else:
        actions,names,pages,opens = frames(token.encode(),episode)
    if pack:
        require((len(actions),len(pages),len(names)) == ((37,36,12),(34,34,8))[episode-1],
                "checklist action count")
    if look:
        require((len(actions),len(pages),len(names)) == ((40,39,12),(20,20,8))[episode-1],
                "location action count")
    if sends:
        require((len(actions),len(pages),len(names)) == ((32,31,12),(23,23,8))[episode-1],
                "handoff action count")
    if writer:
        require(sends and episode==1,"unexpected writer")
        names={k:v for k,v in names.items() if v in ("draft","decision","receipt","firstnote")}
        require(list(names.values())==["draft","decision","receipt","firstnote"],"writer captures")
    if cards:
        require((len(actions),len(pages),len(names)) == ((529,526,13),(34,34,7))[episode-1],
                "postcard action count")
    repeats = {256:1,513:257,514:1} if cards and episode==1 else {}
    sequence = iter(events[events.index("RAR-APP:IPC-OK")+1:-1])
    def expect(value):
        actual = next(sequence,None)
        require(actual == value, "wanted "+value+", got "+str(actual))
    def read(pattern):
        line = next(sequence,"")
        result = re.fullmatch(pattern, line)
        require(result, "bad application report "+line)
        return result.groups()
    for i in range(4):
        expect(f"RAR-LAB:VOLUME-{i}")
    if episode == 1:
        expect("RAR-CHECK:ADMISSION")
        expect("RAR-CHECK:BOUNDS")
        expect("RAR-CHECK:REVOKED")
    expect("RAR-CPU:" + ("183" if arch=="arm64" else "62"))
    launches = []
    widths = []
    width = 320
    panel_scale = scale = 100
    logical_pixels = width * 480
    accepted = 0
    for step,packet in enumerate(actions):
        if devices and type(packet) is tuple:
            require(width==640 and device is None and type(packet[1]) is bool, "device delivery")
            expect("RAR-LAB:INPUT")
            raw+=1
            if step in names:
                widths.append(width)
            if packet[1]:
                active+=1
                accepted+=1
                logical_pixels+=640*480
            continue
        if devices and width==640:
            require(device is None and packet[:1]==b"U", "unexpected desktop connector")
            values = tuple(map(int,read(r"RAR-DEVICE:(\d+)"+r",(\d+)"*12)))
            device = device_counts(kind,episode,values,raw,active)
        if devices:
            require(packet[:1] in (b"D",b"U",b"T",b"I",b"S"), "desktop injection")
        expect(">" if cards and step>=96 else "RAR-LAB:NEXT")
        if step in names:
            widths.append(width)
        extended = bool(packet[0]&128)
        require(2<=len(packet)<=14 and (not extended or (cards and len(packet)>=5)),
                "connector framing")
        stamp = int.from_bytes(packet[1:5],"little") if extended else packet[1]
        require((stamp>255)==extended and stamp>0, "connector header")
        if step in repeats or (not cards and stamp==accepted):
            require(not cards or stamp==repeats[step], "wrong replay")
            continue
        require(stamp==accepted+1,"connector ordering")
        packet=bytes([packet[0]&127,0])+packet[5 if extended else 2:]
        accepted += 1
        if packet[:1]==b"D":
            width = 640
            scale = 100
        if packet[:1]==b"U":
            width = 320
            scale = panel_scale
        if packet[:1]==b"Z":
            require(len(packet)==3 and packet[2] in (100,110,125), "scale")
            scale = packet[2]
            if width == 320:
                panel_scale = scale
        if packet[:1]!=b"S":
            logical_pixels += (width*100//scale) * (48000//scale)
        if accepted in opens:
            mark,rights = opens[accepted]
            values = read(r"RAR-OPEN:(\d+),([a-zA-Z])" + r",(\d+)"*10)
            require(values[:3]==(str(accepted),mark,str(rights)), "launch identity")
            dispatch,paint,total,ops,native,calls,translated,peak,revision = map(int,values[3:])
            require(total >= dispatch+paint and total<6000 and ops > 0 and revision>0 and peak>0,
                    "launch metrics")
            route = "adapted" if mark in "TUCFJSHWYMKAIO" else "fallback" if mark in "RGZQ" else "direct"
            require((translated>0)==(route=="adapted"), "wrong execution engine")
            launches.append(dict(step=accepted,code=mark,route=route,rights=rights,revision=revision,
                                 dispatch_ticks=dispatch,paint_ticks=paint,open_ticks=total,
                                 instructions=ops,native_instructions=native,calls=calls,
                                 lowered_operations=translated,peak=peak))
    with_profiles = "profiles" in names.values() or "work" in names.values()
    require(width == 320, "missing undock")
    if devices:
        require(device is not None, "unretired keyboard")
        device_states(kind,episode,actions,names,pages,launches)
    elif pack:
        pack_states(episode,pages,launches)
    elif look:
        look_states(episode,pages,launches)
    elif sends:
        send_states(episode,pages,launches)
    elif cards:
        postcard_states(episode,pages,launches)
    elif routes:
        expected_opens = [[("S",1),("s",1),("W",3),("y",3),("S",1),("H",1)],
                          [("Y",3),("Z",3),("v",1),("v",3),("H",1),("h",1)]]
        require([(row["code"],row["rights"]) for row in launches] == expected_opens[episode-1]
                and pages.count("!") == (episode-1)*2, "incorrect application or grant")
    else:
        require(len(launches)==(8 if with_profiles else 7), "incomplete app journey")
    if with_profiles:
        check_work = launches[-1]
        require(check_work["code"]==("T" if episode==1 else "t") and
                check_work["rights"]==3 and pages.count("&")==2, "app profile scope")
    expect("RAR-PAGES:"+(pages[:256]+"+" if len(pages)>256 else pages))
    expect("RAR-MODEL:"+reference["model"])
    extras = {}
    older = run["source"] in {
        "c7163dec6999477d8952b2bd3560992e2f1d7f2e",
        "b262e8435567c0c560afdc6cdb309a020229357b",
        "3bc0c0f944bc4f31d32e44736179e756e7f9af3f",
    }
    if not older:
        summary = tuple(map(int,read(r"RAR-REPAINT:(\d+)"+r",(\d+)"*7)))
        full,part,skipped,sent,total,compose,scan,peak = summary
        require(summary[:5] == reference.get("damage") and full > 0 and part > 0 and
                full+part+skipped == accepted and 0 < sent < total == logical_pixels and
                0 < compose+scan < 6000 and peak <= compose+scan, "presentation cost")
        extras["repaint"] = dict(full=full,partial=part,skipped=skipped,submitted_pixels=sent,
                                  possible_pixels=total,compose_ticks=compose,scan_ticks=scan,
                                  max_partial_ticks=peak)
    count,replays,alerts,opening,event,resize,redraw,exchanges,scratch=map(int,
        read(r"RAR-COST:(\d+)"+r",(\d+)"*8))
    require(count == accepted and count+replays+raw-active == len(actions)
            and replays==(len(repeats) if cards else int(episode==1))
            and alerts==int(episode==1 and not routes and not cards and not sends and not look and not pack and not devices)
            and opening==max(row["open_ticks"] for row in launches) and
            max(event,resize,redraw)<6000 and exchanges>20 and 640*480*4<=scratch<=2097152, "activity totals")
    if devices:
        require(device["ipc"]<exchanges and device["max_ticks"]<=event, "device subtotals")
        extras["devices"]=device
    expect("RAR-CHECK:DEVICE" if devices else "RAR-CHECK:PACKING-FLOOR" if pack else "RAR-CHECK:LOCATION" if look else "RAR-CHECK:CARD-FLOOR" if sends else "RAR-CHECK:POSTCARD-FLOOR" if cards else "RAR-CHECK:BOTH-FLOORS" if routes else "RAR-CHECK:ROLLBACK")
    expect("RAR-ISOLATION:APP-STORAGE")
    shell,worker = map(int,read(r"RAR-SAMPLED:(\d+),(\d+)"))
    require(scratch <= shell < 3145728 and 0 < worker < 3145728, "stack samples")
    expect("RAR-LAB:RETURN")
    expect("RAR-APP:NATIVE-RESUMED")
    expect("RAR-APP:STORAGE-OK")
    require(not list(sequence),"trailing optional event")
    labels = [*names.values(),"native"]
    require(set(reference)==set(labels)|({"model"} if older else {"model","damage"}),
            "missing or extra comparison")
    widths.append(width)
    for label,w,encoded in zip(labels,widths,boot["frames"],strict=True):
        image = base64.b64decode(encoded,validate=True)
        raster(image,w,12)
        require(sha(image)==reference[label],"scanout mismatch: "+label)
    require(boot["disk"] != sha(bytes(8388608)) and
            (episode==1 or boot["disk"] != episodes[0]["disk"]), "missing write")
    require(len(boot["elapsed_ms"]) == 7+len(actions) and
            boot["elapsed_ms"] == sorted(boot["elapsed_ms"]), "step timings")
    return dict(cpu=arch,launches=launches,events=count,stale=replays,notices=alerts,
                max_action_ticks=event,max_mode_ticks=resize,max_paint_ticks=redraw,ipc=exchanges,
                render_bytes=scratch,sampled_stack_bytes=dict(shell=shell,worker=worker),
                model=reference["model"],captures=labels,widths=widths,compared=True, **extras)


# Expected label order and geometry are independent of the gesture generator.
REMOVAL = {
    1: (("review","trail","upgrade","updated","native"),(320,320,640,320,320),".???TTTT^^UUU."),
    2: (("opening","selected","docked","pasted","saved","compact"),(320,320,640,640,640,320),None),
    3: (("fresh","prior","advanced","native"),(320,320,320,320),".??uu."),
}


CLIENTS = {
    1: (("catalog","factor","review","trail","upgrade","updated","retained","native"),
        (320,320,320,320,640,320,320,320),".NNNNN.???TTTT^^UUU.N."),
    2: (("opening","selected","clear","division","docked","product","restored","saved",
         "percent","large","returned"),(320,320,320,320,640,640,640,640,640,320,320),None),
    3: (("fresh","prior","advanced","cleared","native"),(320,320,320,320,320),".??uu.N."),
}


def removal_reference(run, raw):
    require(len(raw)<=4096 and raw.endswith(b"\n") and re.fullmatch(rb"[ -~\n]+",raw), "removal replay length")
    lines = iter(raw.decode("ascii").splitlines())

    def read(pattern):
        match = re.fullmatch(pattern, next(lines,""))
        require(match, "removal replay order")
        return match.groups()

    cpu = "x64" if run["arch"]=="arm64" else "arm64"
    read("SOURCE " + re.escape(run["source"]))
    read("JOB " + cpu + "," + re.escape(run["second"]))
    previous = None
    result = {}
    value = "([0-9a-f]{64})"
    views = CLIENTS if run.get("scenario")=="clients" else REMOVAL
    for i,(names,widths,pages) in views.items():
        record = dict(labels=names, widths=widths, images=[], compared=True)
        for name in names:
            if name=="native":
                model, = read(f"MODEL {i} " + re.escape(pages) + " " + value)
                area, = read(f"AREA {i} "+r"([0-9]+(?:,[0-9]+){4})")
                record.update(model=model, pages=pages, area=tuple(map(int,area.split(","))))
            image, = read(f"IMAGE {i} {name} "+value)
            record["images"].append(image)
        before,after = read(f"TREE {i} " + value + " " + value)
        require(len(set(record["images"])) == len(names) and (before!=after)==(i==2) and
                (previous is None or previous==before), "removal tree or views")
        record.update(before=before,after=after)
        previous = after
        result[i] = record
    require(next(lines,None) is None, "extra removal reference")
    return result


def removal_proof(run,boot,events,episodes,reference):
    i = len(episodes)+1
    stage = reference[i].copy()
    times = boot["elapsed_ms"]
    clients = run.get("scenario")=="clients"
    triggers = (30,38,16) if clients else (21,20,13)
    require(len(times)==triggers[i-1] and all(type(t) is int and 0<=t<=40001 for t in times)
            and sorted(times)==times, "removal triggers")
    require(re.fullmatch("[0-9a-f]{64}",boot["disk"]) and
            all(e["disk"]!=boot["disk"] for e in episodes), "removal disk")
    artifact = run["records"][2 if i==2 else 0]["output"]
    require(boot["artifact"]==artifact and boot["episode"]==i, "removal boot selection")
    docs, apps = boot["documents"],boot["applications"]
    require(all(re.fullmatch("[0-9a-f]{64}",v) and v!=sha(bytes(4194304))
                for v in [docs,apps]) and docs!=apps, "volume digests")
    if i>1:
        prior = episodes[-1]["removal"]
        require((prior["apps_sha256"]==apps)==(i==2) and prior["documents_sha256"]!=docs,
                "unexpected volume change")
    for data,expected,width in zip(boot["frames"],stage["images"],stage["widths"],strict=True):
        image = base64.b64decode(data, validate=True)
        require(sha(image)==expected, "removal screen")
        raster(image,width,12)
    sequence = iter(events[events.index("RAR-APP:IPC-OK")+1:-1])

    def expect(text):
        require(next(sequence,None)==text,"removal expected "+text)

    def numbers(prefix,count):
        text = next(sequence,"")
        require(re.fullmatch(re.escape(prefix)+r"\d+"+r",\d+"*(count-1),text),
                "removal report "+text)
        return tuple(map(int,text[len(prefix):].split(",")))

    if i==2:
        expect("RAR-CONTINUE:NATIVE")
    for n in range(4):
        expect(f"RAR-LAB:VOLUME-{n}")
    expect("RAR-WORK:SNAPSHOT="+stage["before"])
    if i==2:
        packets,commits = (30,2) if clients else (14,1)
        for _ in range(packets):
            expect("RAR-LAB:NEXT")
        count,saves,auto,worst = numbers("RAR-WORK:SESSION=",4)
        require(count==packets and saves==commits and auto<=commits and worst<6000, "continued session")
        stage.update(commits=saves, autosaves=auto, max_event_ticks=worst)
    else:
        expect("RAR-CPU:" + ("62" if run["arch"]=="arm64" else "183"))
        opens = {4:("T",15),10:("U",11)} if i==1 else {3:("u",3)}
        if clients and i==1:
            opens = {10:("T",15),16:("U",11)}
        times = []
        for step in range(1,len(stage["pages"])+1):
            expect("RAR-LAB:NEXT")
            if step not in opens:
                continue
            code,rights = opens[step]
            dispatch,paint,total,ops,_,calls,translated,peak,revision = numbers(
                f"RAR-OPEN:{step},{code},{rights},",9)
            require(dispatch+paint<=total<6000 and min(ops,calls,peak,revision)>0 and
                    (translated>0)==(i==1), "execution route and costs")
            times.append(total)
        expect("RAR-PAGES:"+stage["pages"])
        expect("RAR-MODEL:"+stage["model"])
        full,part,skip,sent,total,compose,scan,peak = numbers("RAR-REPAINT:",8)
        require((full,part,skip,sent,total)==stage["area"] and 0<sent<=total and
                full+part+skip==len(stage["pages"]) and peak<=compose+scan<6000,
                "removal repaint")
        count,stale,alerts,launch,event,resize,redraw,ipc,scratch = numbers("RAR-COST:",9)
        require(count==len(stage["pages"]) and stale==0 and alerts==int(i==1) and
                launch==max(times) and max(event,resize,redraw)<6000 and ipc>0 and
                640*480*4<=scratch<=2097152, "removal cost")
        expect("RAR-CHECK:ROLLBACK")
        original = run["source"] in (
            "a95a1cadd725ceb2d4b463dcf9aceb5ee00b0327",
            "a9f29fc3c115b2ff8f7a8c608c08a0f1b94b17b3",
        )
        expect("RAR-CONTINUE:SHUTDOWN" if original else "RAR-CONTINUE:ACK-RELEASE")
        if not original:
            stage["worker_acknowledged"] = True
    if clients:
        slot,actions,total,peak,client,sampled = numbers("RAR-CLIENT:",6)
        require(slot==(4 if i==2 else 5) and actions==(5,24,1)[i-1] and
                0<=peak<250 and peak<=total<=peak*actions and
                0<client<3145728 and 640*480*4<=sampled<3145728,"client report")
        expect("RAR-LAB:CLIENT-CHECK")
        expect("RAR-ISOLATION:NATIVE-DISPLAY")
        expect("RAR-CLIENT:RETIRED")
        stage.update(client=dict(slot=slot,requests=actions,total_ticks=total,max_ticks=peak,
                                 sampled_stack_bytes=client,shell_stack_bytes=sampled,retired=True))
    if i!=2:
        shell,worker = numbers("RAR-SAMPLED:",2)
        require(scratch<=shell<3145728 and 0<worker<3145728,"removal tasks")
        stage.update(opens=times, notices=alerts, exchange_count=ipc)
    if i!=2 or clients:
        expect("RAR-LAB:RETURN")
        expect("RAR-APP:NATIVE-RESUMED")
    expect("RAR-WORK:SNAPSHOT="+stage["after"])
    if i!=2:
        expect("RAR-APP:STORAGE-OK")
    require(next(sequence,None) is None,"extra removal event")
    return dict(stage,artifact_sha256=artifact,documents_sha256=docs,apps_sha256=apps)


# Independently pin the entire ordered offline argv. Private Ethernet adds
# a reviewed five-argument suffix and moves fixed paths into one of two
# private directories. paired_inventory checks the descriptor and NIC.
BOARD_ARGV = {
    "arm64": "8a9b70ee0deaae64b9d5fcf1e2c4cb56a3cefbb3bee1aea986ff151ada3bc72a",
    "arm64-seat": "0f932d8b8f534934475ffaefd780c8de2782d24615a3910bad1aa2f2fa0366c9",
    "x86_64": "401ed8142c6a05e485af0f61f260c422fffc817e581c1a0e322c6e57ca7db7df",
}


def board_inventory(arch, args, seat, link=None):
    require(arch in ("arm64","x86_64") and type(args) is list and 1 <= len(args) <= 64 and
            all(type(v) is str and len(v)<=256 and v.isascii() for v in args), "board command")
    if link is not None:
        require(not seat and link in (0,1), "board profile")
        prefix = f"/tmp/peer{link}/"
        original = args[:-5]
        args = [v.replace(prefix, "/tmp/") for v in original]
        require([v.replace("/tmp/", prefix) for v in args] == original, "private paths")
    key = "arm64-seat" if seat and arch=="arm64" else arch
    require(sha(json.dumps(args, separators=(",",":")).encode()) == BOARD_ARGV[key], "board argv")


def seat_reference(run, raw):
    require(type(raw) is bytes and len(raw)<=2048 and raw.endswith(b"\n"), "seat reference")
    lines=raw.decode("ascii").split("\n")
    require(len(lines)==17 and lines[:2]==["SOURCE "+run["source"],"DESKTOP "+run["nonce"]]
            and lines[15:]==["PAINTED 41",""], "seat source or counts")
    hashes=[]
    for i,line in enumerate(lines[2:13]+lines[14:15]):
        digest=re.fullmatch(f"RASTER {i} "+r"([0-9a-f]{64})",line)
        require(digest is not None,"seat reference raster")
        hashes.append(digest[1])
    tree=re.fullmatch(r"SNAPSHOT ([0-9a-f]{64})",lines[13])
    require(tree is not None and len(hashes)==12,"seat reference tree")
    return hashes,tree[1]


def seat_evidence(boot, events, episodes, reference):
    hashes,tree=reference
    labels=["compact","docked","typed","selected","focus","target","cancelled","saved",
            "held","resumed","autosave","reopen"]
    indexes=[11] if episodes else list(range(11))
    require(len(boot["frames"])==len(indexes),"seat captures")
    for i,frame in zip(indexes,boot["frames"],strict=True):
        ppm=base64.b64decode(frame,validate=True)
        raster(ppm,640 if 1<=i<=8 else 320)
        require(sha(ppm)==hashes[i],"seat screen mismatch")
    evidence=dict(compared=True,tree_sha256=tree,captures=[labels[i] for i in indexes])
    trace=events[events.index("RAR-APP:IPC-OK")+1:-1]
    expected=[f"RAR-LAB:VOLUME-{i}" for i in range(4)]
    proof="RAR-WORK:SNAPSHOT="+tree
    times=boot["elapsed_ms"]
    if episodes:
        require(boot["disk"]==episodes[0]["disk"] and len(times)==7,"seat reader")
        require(trace==expected+[proof,"RAR-LAB:REOPEN"],"seat readback")
        return dict(evidence,read_only=True)
    require(boot["disk"]!=sha(bytes(8388608)) and len(times)==84,"seat storage")
    expected+=["RAR-LAB:TOUCH","RAR-LAB:COMPOSE","RAR-LAB:COMPACT"]+["RAR-LAB:INPUT"]*72
    require(trace[:len(expected)]==expected and len(trace)==len(expected)+6,
            "seat observations")
    end=trace[len(expected):]
    require(end[1:]==["RAR-LAB:UNDOCK","RAR-SEAT:RETIRED","RAR-LAB:RESUME",proof,"RAR-LAB:STORED"],
            "seat transitions")
    row=re.fullmatch(r"RAR-SEAT:TIMES=72,41,1,"+r"([0-9]{1,4}),"*6+r"([0-9]{1,4})",end[0])
    require(row is not None,"seat counters")
    peak,empty,idle,span,lower,p95,maximum=map(int,row.groups())
    require(1<=peak<=32 and empty+12+72+1<=8192 and 0<idle<=span<3600 and span>=12 and
            0<=lower<=p95<=maximum<3600 and 650<=times[-2]-times[-3]<=10000,
            "seat timing or resource bounds")
    return dict(evidence, reports=72, redraws=41, desktop_saves=1, peak_reports=peak,
                empty_polls=empty, idle_ticks=idle, observed_ticks=span, lower_median_ticks=lower,
                p95_ticks=p95, maximum_ticks=maximum)


def verify(directory, app_fixture=None, native_reference=None):
    run = json.loads((directory / "run.json").read_bytes())
    require(run["passed"] is True, "failed run")
    require(run["images"] == json.loads(Path(__file__).with_name("images.json").read_bytes()), "images")
    records = run["records"]
    forwarding = run["scenario"] in FORWARDS
    pair = forwarding or run["scenario"] in ("pair","offline","decline","unpaired","silent","lostreceipt","localtimeout","offertimeout")
    legacy = run["controller"] == "ac9976855ed8bc80baa035647b091af668b1229c"
    if pair:
        require((legacy and run["scenario"]=="pair" and "paired_review" not in run) or
                (not legacy and type(run.get("paired_review")) is int and run["paired_review"]==1),
                "paired contract")
    routes = run["scenario"] in ("routes_arm64","routes_x64")
    cards = run["scenario"] in ("cards_arm64","cards_x64")
    pack = run["scenario"] in ("pack_arm64","pack_x64")
    look = run["scenario"] in ("look_arm64","look_x64")
    sends = run["scenario"] in ("send_arm64","send_x64")
    devices = run["scenario"] in DEVICE_APPS
    applications = devices or pack or routes or cards or sends or look or run["scenario"] in ("apps_arm64","apps_x64")
    seat = run["scenario"]=="seat"
    clients = run["scenario"]=="clients"
    removal = clients or run["scenario"]=="removal"
    require(pair or applications or removal or seat or run["scenario"] in ("session","boot","workspace","persistence","recovery"),
            "unknown scenario")
    require(run["arch"] in ("arm64","x86_64") and
            all(re.fullmatch("[0-9a-f]{40}",run[k]) for k in ("source","controller")),"profile")
    require(run["nonce"]!=run["second"], "challenge collision")
    other = ["peer-a","peer-b"] if pair else ["native-a","native-b"] if removal else []
    if forwarding:
        other.extend(("writer-a","writer-b"))
    phases = ["build-a", "build-b", *other, "launch"]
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
    builds = [("build",run["arch"])]
    if pair:
        builds.append(("peer",run["peer"]))
    if forwarding:
        builds.append(("writer",run["arch"]))
    if removal:
        builds.append(("native",run["arch"]))
    for label,arch in builds:
        measured=image_report(directory,label+"-a",arch)
        require(measured == image_report(directory,label+"-b",arch), "image measurements")
        if measured:
            expected={"application.elf","runtime.elf"} if applications or label=="writer" or (removal and label=="build") else {"application.elf"}
            if clients:
                expected.add("calculator.elf")
            require(set(measured)==expected, "wrong user programs")
            summary[label+"_images"]=measured
        else:
            require(not applications and not removal and not forwarding, "no optional image measurements")
    if clients:
        require(summary["native_images"]["calculator.elf"]==summary["build_images"]["calculator.elf"],
                "different native client")
    if applications:
        if native_reference is None:
            with (directory/"reference.txt").open("rb") as src:
                native_reference=src.read(4097)
        reference = host_measurements(native_reference,run)
        # Use the local fixed fixture, never a path from the result record.
        scope = {}
        fixture = (Path(__file__).with_name("device_apps.py" if devices else "packing.py" if pack else "look.py" if look else "sends.py" if sends else "postcards.py" if cards else "routes.py" if routes else "app_frames.py").read_bytes()
                   if app_fixture is None else app_fixture)
        exec(compile(fixture, "app_frames", "exec"),scope)
    if pair:
        c,d = records[2:4]
        require(c["input"] == d["input"] == a["input"] and c["program"] == d["program"]
                and c["program"] != a["program"] and c["output"] == d["output"], "peer reproduction")
        require({run["arch"],run["peer"]}=={"arm64","x86_64"} and run["volume"]!=run["other_volume"]
                and len({run["nonce"],run["second"],run["third"]})==3, "separation")
        primary=(directory/"build-a.out").read_bytes()
        peer=(directory/"peer-a.out").read_bytes()
        payload=primary+peer
        if forwarding:
            x,y=records[4:6]
            require(x["input"]==y["input"]==a["input"] and x["program"]==y["program"]
                    and x["program"] not in (a["program"],c["program"])
                    and x["output"]==y["output"]!=a["output"], "offline writer reproduction")
            require(len({run[k] for k in ("nonce","second","third","writer")})==4,
                    "writer challenge reused")
            blobs=(primary,peer,(directory/"writer-a.out").read_bytes())
            packed=[]
            for blob,isa in zip(blobs,(run["arch"],run["peer"],run["arch"]),strict=True):
                require(len(blob)==16777216 if isa=="x86_64" else 1024<=len(blob)<=4194304,
                        "forward artifact bounds")
                packed.append(blob.rstrip(b"\0") if isa=="x86_64" else blob)
            payload=b"".join(packed)
            require(run["packed"]==list(map(len,packed)) and len(payload)<=20*1024*1024,
                    "forward packing")
            summary.update(writer_build_sha256=x["output"],writer_build_count=2)
        require(launch["input"] == sha(payload), "paired launch input")
        summary.update(peer_build_sha256=c["output"],peer_build_count=2,peer=run["peer"])
        if not legacy:
            if native_reference is None:
                with (directory/"reference.txt").open("rb") as src:
                    native_reference=src.read(4097)
            renderer=FIRST_RENDERER if run["controller"]==FIRST_REVIEW else REVIEW_RENDERER
            if forwarding:
                renderer=FORWARD_RENDERER
                first,sep,rest=native_reference.partition(b"\nSOURCE ")
                require(sep and len(native_reference)<=4096,"compound reference")
                native_reference=first+b"\n"
                writer=dict(run,nonce=run["writer"],
                            scenario="send_x64" if run["arch"]=="arm64" else "send_arm64")
                results=host_measurements(b"SOURCE "+rest,writer)
                require(not results[2],"unexpected second writer boot")
                initial=results[1]
                scope={}
                fixture=Path(__file__).with_name("sends.py").read_bytes() if app_fixture is None else app_fixture
                exec(compile(fixture,"sends","exec"),scope)
            summary["renderer_sha256"]=renderer
            reference=paired_reference(run,native_reference,renderer)
    elif removal:
        c,d = records[2:4]
        require(c["input"]==d["input"]==a["input"] and c["program"]==d["program"]
                and c["program"]!=a["program"] and c["output"]==d["output"]!=a["output"],
                "native-only reproduction")
        require(len({run["nonce"],run["second"],run["third"]})==3,"removal challenge collision")
        pair_bytes = (directory/"build-a.out").read_bytes()+(directory/"native-a.out").read_bytes()
        require(launch["input"]==sha(pair_bytes),"removal launch input")
        if native_reference is None:
            with (directory/"reference.txt").open("rb") as src:
                native_reference=src.read(4097)
        reference = removal_reference(run,native_reference)
        summary.update(native_build_sha256=c["output"],native_build_count=2)
    else:
        require(a["output"] == launch["input"], "launch input")
    boots = json.loads(out)
    tokens = [run["writer"],run["nonce"]] if forwarding else [run["nonce"]]
    if seat:
        if native_reference is None:
            with (directory/"reference.txt").open("rb") as src:
                native_reference=src.read(2049)
        reference=seat_reference(run,native_reference)
        require(run["nonce"]!=run["second"],"seat nonce reuse")
    if applications or pair or removal or seat or run["scenario"] in ("persistence","session","recovery"):
        tokens.append(run["second"])
    if pair or removal:
        tokens.append(run["third"])
    require(len(boots) == len(tokens), "count")
    episodes = []
    for boot, token in zip(boots,tokens,strict=True):
        boot_identity(boot, len(episodes)+1)
        serial = base64.b64decode(boot["serial"], validate=True)
        role=len(episodes)-int(forwarding)
        isa=run["peer"] if pair and role>0 else run["arch"]
        events = transcript(serial,isa,token)
        board_inventory(isa,boot["argv"],seat or devices,role if pair and 0<=role<2 else None)
        extra = {}
        if seat:
            extra["devices"]=seat_evidence(boot,events,episodes,reference)
        if applications:
            extra["applications"]=optional(run,boot,events,episodes,
                                           reference[len(episodes)+1],scope["typing_frames" if devices else "pack_frames" if pack else "look_frames" if look else "send_frames" if sends else "postcard_frames" if cards else "route_frames" if routes else "app_frames"])
        if forwarding and role==-1:
            require("-netdev" not in boot["argv"], "offline writer adapter")
            extra["applications"]=optional(writer,boot,events,[],initial,scope["send_frames"],writer=True)
        elif pair:
            if forwarding and role==0:
                require(boot["disk"]==episodes[0]["disk"],"forwarded disk changed")
            extra["connection"] = (paired(run,boot,events,episodes) if legacy else
                                   sharing(run,boot,events,episodes[int(forwarding):],reference))
        if removal:
            extra["removal"] = removal_proof(run,boot,events,episodes,reference)
        if run["scenario"] == "recovery":
            if native_reference is None:
                with (directory/"reference.ppm").open("rb") as src:
                    native_reference=src.read(1024*1024)
            require(len(native_reference) < 1024*1024, "recovery reference cap")
            extra["recovery"] = recovery(run,boot,events,episodes,native_reference)
        if run["scenario"] == "workspace":
            extra["presentation"] = workspace(boot,events,token,directory,run["source"],native_reference)
        if run["scenario"] == "session":
            extra["application"] = session(run,boot,events,episodes,directory,native_reference)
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
