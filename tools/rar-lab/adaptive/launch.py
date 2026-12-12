"""RAR Lab private launch phase. No checkout, Docker socket or network."""
import base64
import re
import select
import shutil
import resource
import socket
import time


def profile(arch):
    common = ["-accel", "tcg,tb-size=32", "-smp", "1", "-m", "256M", "-nodefaults",
              "-no-user-config", "-display", "none", "-monitor", "none", "-serial", "stdio",
              "-nic", "none", "-no-reboot", "-no-shutdown", "-qmp",
              "unix:/tmp/control.sock,server=on,wait=off", "-sandbox",
              "on,obsolete=deny,elevateprivileges=deny,spawn=deny,resourcecontrol=deny",
              "-drive", "if=none,id=data,format=raw,file=/tmp/data.bin,cache=writeback"]
    if arch == "arm64":
        return ["/usr/bin/qemu-system-aarch64", "-machine", "virt-7.2,gic-version=2",
                "-cpu", "cortex-a57", "-kernel", "/tmp/input.bin", "-device", "ramfb",
                *common, "-global", "virtio-mmio.force-legacy=false",
                "-device", "virtio-blk-device,drive=data"]
    if arch == "x86_64":
        return ["/usr/bin/qemu-system-x86_64", "-machine", "q35", "-cpu", "qemu64",
                "-device", "VGA", "-drive",
                "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE.fd",
                "-drive", "if=pflash,format=raw,file=/tmp/vars.fd",
                "-drive", "if=ide,format=raw,file=/tmp/boot.bin,media=disk",
                *common, "-device", "isa-ide,id=ide-data,iobase=496,iobase2=1014,irq=14",
                "-device", "ide-hd,drive=data,bus=ide-data.0,unit=0,serial=RAR-LAB-DATA-01"]
    raise ValueError("unsupported machine")


def artifact(arch, blob, expected):
    check(digest(blob) == expected, "input changed")
    if arch == "arm64":
        check(1024 <= len(blob) <= 4194304 and blob[:7] == b"\x7fELF\x02\x01\x01" and
              blob[16:20] == b"\x02\x00\xb7\x00", "AArch64 executable")
    elif arch == "x86_64":
        check(len(blob) == 16777216 and blob[:3] == b"\xeb\x3c\x90" and
              blob[510:512] == b"\x55\xaa", "FAT16 image")
    else:
        raise ValueError("unknown guest")


def capture(frame, control="/tmp/control.sock"):
    # QMP is private to this process and QEMU. No forwarding of guest text.
    path = "/tmp/capture" + str(frame) + ".ppm"
    with socket.socket(socket.AF_UNIX) as q:
        q.settimeout(2)
        q.connect(control)
        with q.makefile("rb") as stream:
            check("QMP" in json.loads(stream.readline(8192)), "QMP greeting")
            for command in [{"execute": "qmp_capabilities"},
                            {"execute": "screendump", "arguments": {"filename": path}}]:
                q.sendall(json.dumps(command).encode() + b"\n")
                for _ in range(10):
                    msg = json.loads(stream.readline(8192))
                    if "event" not in msg:
                        check(msg == {"return": {}}, "capture response")
                        break
                else:
                    raise ValueError("QMP event flood")
    with open(path, "rb") as f:
        ppm = f.read(4194305)
    check(len(ppm) <= 4194304 and ppm.startswith(b"P6\n"), "capture cap")
    return base64.b64encode(ppm).decode("ascii")


def session_frames(nonce):
    """Fixed synthetic user inputs. The guest has no command or path channel."""
    def click(kind, epoch, x, y):
        return kind + bytes([epoch]) + x.to_bytes(2, "little") + y.to_bytes(2, "little")

    def text(kind, epoch, data):
        check(1 <= len(data) <= 8, "input size")
        return kind + bytes([epoch, len(data)]) + data

    steps = []
    def tap(x,y):
        steps.append(click(b"T", 1, x, y))
    def compose(data):
        steps.append(text(b"I", 1, data))
    def key(code):
        steps.append(bytes([ord("C"),2,code]))
    def command(data):
        for i in range(0,len(data),8):
            steps.append(text(b"K",2,data[i:i+8]))
        key(1)

    tap(277,208)
    compose(nonce)
    tap(120,450)  # Files after inactivity save
    tap(284,24)   # New document
    compose(b"Logbook")
    tap(220,190)  # Done
    compose(b"Train ")
    compose(nonce)
    tap(292,24)   # Save
    tap(200,452)  # Terminal
    for part in (b"cat Jour", b"nal/Logb", b"ook"):
        compose(part)
    tap(285,390)
    captures = {3, 5, len(steps)}
    steps.append(bytes([ord("D"), 1, 2, 128, 2, 224, 1, 6]))
    for cmd in (b"cp Journal/Logbook Trip", b"mkdir A", b"mv Trip A/Path",
                b"trash A/Path", b"bin", b"restore 7"):
        command(cmd)
    key(34)
    for x,y in ((252,150),(244,252)):
        steps.append(click(b"B", 2, x,y))
    captures.add(len(steps))
    steps.append(b"Z\x02\x7d")
    captures.add(len(steps))
    steps.append(bytes([ord("C"),3,31]))
    steps.append(bytes([ord("U"),3,2,1]))
    captures.add(len(steps))
    steps.append(b"S\x04")
    check(len(captures)==6 and len(steps)<64 and all(len(s)<=11 for s in steps),"script bound")
    return steps,captures


def boot(arch, scenario, nonce, episode, volume, writer=False):
    if arch == "x86_64":
        shutil.copyfile("/tmp/input.bin", "/tmp/boot.bin")
        shutil.copyfile("/usr/share/OVMF/OVMF_VARS.fd", "/tmp/vars.fd")
    args = profile(arch)
    devices = scenario in ("keys_arm64", "keys_x64", "type_arm64", "type_x64")
    if (scenario == "seat" or devices) and arch == "arm64":
        # q35 already has its own emulated i8042. The other board uses
        # exactly two modern MMIO devices. Never open a host input backend.
        args += ["-device", "virtio-keyboard-device", "-device", "virtio-mouse-device"]
    # A guest can only solicit the next fixed lab event, once and in order.
    # No host paths, filenames, guest commands or shell are accepted.
    routes = scenario in ("routes_arm64","routes_x64")
    cards = scenario in ("cards_arm64","cards_x64")
    pack = scenario in ("pack_arm64","pack_x64")
    look = scenario in ("look_arm64","look_x64")
    sends = scenario in ("send_arm64","send_x64")
    optional = devices or pack or routes or cards or sends or look or scenario in ("apps_arm64", "apps_x64")
    check(type(writer) is bool and (not writer or (sends and episode==1 and
          scenario==("send_x64" if arch=="arm64" else "send_arm64"))), "offline writer")
    capture_base = 80 if writer else episode*20
    clients = scenario == "clients"
    detach = clients or scenario == "removal"
    mode = {"removal": {1:b"E",2:b"N",3:b"e"}.get(episode),
            "clients": {1:b"E",2:b"N",3:b"e"}.get(episode),
            "seat": b"M" if episode == 1 else b"m",
            "keys_arm64": b"5" if episode == 1 else b"6",
            "keys_x64": b"7" if episode == 1 else b"8",
            "type_arm64": b"9" if episode == 1 else b"0",
            "type_x64": b"Y" if episode == 1 else b"y",
            "pack_arm64": b"1" if episode == 1 else b"2",
            "pack_x64": b"3" if episode == 1 else b"4",
            "look_arm64": b"C" if episode == 1 else b"c",
            "look_x64": b"S" if episode == 1 else b"s",
            "send_arm64": b"Q" if episode == 1 else b"q",
            "send_x64": b"Z" if episode == 1 else b"z",
            "cards_arm64": b"F" if episode == 1 else b"f",
            "cards_x64": b"O" if episode == 1 else b"o",
            "routes_arm64": b"I" if episode == 1 else b"i",
            "routes_x64": b"K" if episode == 1 else b"k",
            "apps_arm64": b"G" if episode == 1 else b"g",
            "apps_x64": b"X" if episode == 1 else b"x", "boot": b"B", "workspace": b"W", "persistence": b"P" if episode == 1 else b"R",
            "recovery": b"D" if episode == 1 else b"V",
            "session": b"J" if episode == 1 else b"A", "paired_read": b"T", "empty_read": b"t"}[scenario]
    exchanges = [(b"RAR-LAB:READY", nonce + b"\n" + mode)]
    if optional or detach or scenario in ("persistence", "workspace", "session", "paired_read", "empty_read", "recovery", "seat"):
        for i in range(4):
            exchanges.append((f"RAR-LAB:VOLUME-{i}".encode(), volume[i*8:i*8+8] + b"\n"))
    if scenario == "recovery":
        exchanges.append((b"RAR-LAB:RECOVERY-VIEW", b"Y"))
    if scenario == "workspace":
        # Fixed virtual display connector. Events fit a UART FIFO even when
        # the consumer is scheduled out. Real scanout is sampled through QMP.
        exchanges.extend([
            (b"RAR-LAB:TOUCH", bytes([ord("T"), 1, 21, 1, 0xd0, 0])),
            (b"RAR-LAB:COMPOSE", b"I\x01\x08" + nonce),
            (b"RAR-LAB:COMPACT", bytes([ord("D"), 1, 2, 128, 2, 224, 1, 6])),
            (b"RAR-LAB:POINTER", bytes([ord("P"), 2, 14, 2, 219, 0])),
            (b"RAR-LAB:KEYS", b"K\x02\x03 \xc2\xb7"),
            (b"RAR-LAB:WIDE", bytes([ord("U"), 2, 2, 1])),
            (b"RAR-LAB:RESUME", b"S\x03"),
        ])
    step = 0
    if mode == b"M":
        commands, snapshots, _ = seat_frames(nonce)
        check(len(commands) == 72 and len(snapshots) == 8, "seat actions")
        exchanges.extend([
            (b"RAR-LAB:TOUCH", b"T\x01\x15\x01\xd0\x00"),
            (b"RAR-LAB:COMPOSE", b"I\x01\x05Desk "),
            (b"RAR-LAB:COMPACT", bytes([ord("D"),1,2,128,2,224,1,6])),
        ])
        exchanges.extend((b"RAR-LAB:INPUT", events) for events in commands)
        exchanges.extend([
            (b"RAR-LAB:UNDOCK", b"U\x02\x02\x01"),
            (b"RAR-LAB:RESUME", b"I\x03\x03 \xc2\xb7"),
            (b"RAR-LAB:STORED", b"Y"),
        ])
    if mode == b"m":
        exchanges.append((b"RAR-LAB:REOPEN", b"Y"))
    if mode == b"J":
        frames, snapshots = session_frames(nonce)
        exchanges.extend((b"RAR-LAB:NEXT", payload) for payload in frames)
    if detach:
        frames, snapshots = removal_frames(nonce, episode, clients)
        check(0 < len(frames) <= 30 and len(snapshots) <= 10, "removal input bound")
        exchanges.extend((b"RAR-LAB:NEXT", payload) for payload in frames)
        if clients:
            exchanges.append((b"RAR-LAB:CLIENT-CHECK", b"Y"))
        if clients or episode != 2:
            exchanges.append((b"RAR-LAB:RETURN", b"Y"))
    if devices:
        frames, snapshots, _, _ = typing_frames(scenario.split("_")[0], nonce, episode)
        check(0 < len(frames) <= 96 and len(snapshots) == 10, "device input bound")
        for packet in frames:
            if type(packet) is tuple:
                check(len(packet) == 3 and type(packet[0]) is list and len(packet[0]) == 1,
                      "keyboard or pointer")
                exchanges.append((b"RAR-LAB:INPUT", packet[0]))
            else:
                check(type(packet) is bytes and 2 <= len(packet) <= 11, "panel frame")
                exchanges.append((b"RAR-LAB:NEXT", packet))
        exchanges.append((b"RAR-LAB:RETURN",b"Y"))
    elif optional:
        generate = pack_frames if pack else look_frames if look else send_frames if sends else postcard_frames if cards else route_frames if routes else app_frames
        frames, snapshots, _, _ = generate(nonce, episode)
        if writer:
            snapshots = {n:s for n,s in snapshots.items() if s in ("draft","decision","receipt","firstnote")}
            check(len(frames)==32 and len(snapshots)==4, "writer proof")
        check(len(frames) <= (576 if cards else 96), "bounded input")
        exchanges.extend((b"RAR-LAB:NEXT" if index < 96 else b">", payload)
                         for index, payload in enumerate(frames))
        exchanges.append((b"RAR-LAB:RETURN", b"Y"))
    exchanges.append((b"RAR-LAB:COMPLETE", None))
    result = dict(episode=episode, argv=args, frames=[], elapsed_ms=[], complete=False)
    deadline = time.monotonic() + 40
    start = time.monotonic()
    serial = bytearray()
    position = 0
    with open(f"/tmp/qemu{episode}.log", "xb") as err:
        proc = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                stderr=err, env={"PATH": "/usr/bin:/bin", "LC_ALL": "C",
                                                "TMPDIR": "/tmp", "HOME": "/tmp"})
        try:
            while time.monotonic() < deadline:
                if not select.select([proc.stdout], [], [], 0.1)[0]:
                    continue
                chunk = os.read(proc.stdout.fileno(), 4096)
                if not chunk:
                    break
                serial.extend(chunk)
                check(len(serial) <= 65536, "serial cap")
                while (newline := serial.find(b"\n", position)) != -1:
                    line = bytes(serial[position:newline]).rstrip(b"\r")
                    position = newline + 1
                    if b"RAR-PANIC:" in line:
                        return result
                    if not line.startswith(b"RAR-LAB:") and not (cards and line == b">"):
                        continue
                    trigger, reply = exchanges.pop(0)
                    check(line == trigger, "unexpected event")
                    result["elapsed_ms"].append(round(1000 * (time.monotonic() - start)))
                    if reply is None:
                        result["complete"] = True
                        return result
                    if scenario == "workspace" and trigger in (
                            b"RAR-LAB:COMPACT", b"RAR-LAB:WIDE", b"RAR-LAB:RESUME"):
                        result["frames"].append(capture(len(result["frames"])))
                    if scenario == "recovery" and trigger == b"RAR-LAB:RECOVERY-VIEW":
                        result["frames"].append(capture(episode))
                    if devices and trigger == b"RAR-LAB:INPUT":
                        if step in snapshots:
                            result["frames"].append(capture(capture_base + len(result["frames"])))
                        seat_submit(reply)
                        step += 1
                        continue
                    if mode == b"M" and trigger == b"RAR-LAB:INPUT":
                        if step in snapshots:
                            result["frames"].append(capture(len(result["frames"])))
                        if reply:
                            seat_submit(reply)
                        # Later reports in a burst have already been sent.
                        # No report contents or indices travel over UART.
                        step += 1
                        continue
                    if mode in (b"M", b"m") and trigger in (
                            b"RAR-LAB:COMPACT", b"RAR-LAB:UNDOCK", b"RAR-LAB:RESUME",
                            b"RAR-LAB:STORED", b"RAR-LAB:REOPEN"):
                        result["frames"].append(capture((episode-1)*20+len(result["frames"])))
                    if mode == b"J" and trigger == b"RAR-LAB:NEXT":
                        if step == 2:
                            # Let the automatic save run without sending another key.
                            time.sleep(1.15)
                        if step in snapshots:
                            result["frames"].append(capture(len(result["frames"])))
                        step += 1
                    if (optional or detach) and trigger in (b"RAR-LAB:NEXT", b">"):
                        if step in snapshots:
                            result["frames"].append(capture(capture_base + len(result["frames"])))
                        step += 1
                    if (optional or detach) and trigger == b"RAR-LAB:RETURN":
                        result["frames"].append(capture(capture_base + len(result["frames"])))
                    proc.stdin.write(reply)
                    proc.stdin.flush()
            return result
        except Exception as exc:
            result["error"] = str(exc)[:256]
            return result
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(2)
                except subprocess.TimeoutExpired:
                    proc.kill()
            result["status"] = proc.wait(2)
            serial.extend(proc.stdout.read(65537))
            check(len(serial) <= 65536, "serial total")
            if b"RAR-PANIC:" in serial or serial[position:].strip():
                result["complete"] = False
            result["serial"] = base64.b64encode(serial).decode()
            with open(err.name, "rb") as log:
                errors = log.read(65537)
            check(len(errors) <= 65536, "emulator diagnostics cap")
            result["stderr"] = errors.decode(errors="replace")
            result["disk"] = digest(Path("/tmp/data.bin").read_bytes())
            result["seconds"] = round(time.monotonic() - start, 3)


def launch(arch, scenario, expected, nonce, second, volume):
    check(re.fullmatch("[0-9a-f]{32}", volume), "volume fixture")
    resource.setrlimit(resource.RLIMIT_AS, (1536 * 1024**2,) * 2)
    check(re.fullmatch("[0-9a-f]{8}", second) and second != nonce, "second challenge")
    check(scenario in ("keys_arm64","keys_x64","type_arm64","type_x64",
                       "boot", "workspace", "persistence", "session", "recovery", "seat", "apps_arm64", "apps_x64",
                       "routes_arm64", "routes_x64", "cards_arm64", "cards_x64",
                       "send_arm64", "send_x64", "look_arm64", "look_x64", "pack_arm64", "pack_x64"), "fixed scenario")
    check(re.fullmatch("[0-9a-f]{8}", nonce), "nonce")
    blob = sys.stdin.buffer.read(16777217)
    artifact(arch, blob, expected)
    with open("/tmp/input.bin", "xb") as f:
        f.write(blob)
    with open("/tmp/data.bin", "xb") as f:
        f.truncate(8388608)
    results = [boot(arch, scenario, nonce.encode(), 1, volume.encode())]
    if scenario in ("keys_arm64","keys_x64","type_arm64","type_x64",
                    "persistence","session","recovery","seat","apps_arm64","apps_x64",
                    "routes_arm64","routes_x64","cards_arm64","cards_x64",
                    "send_arm64","send_x64","look_arm64","look_x64","pack_arm64","pack_x64") and results[0]["complete"]:
        results.append(boot(arch, scenario, second.encode(), 2, volume.encode()))
    print(json.dumps(results))
