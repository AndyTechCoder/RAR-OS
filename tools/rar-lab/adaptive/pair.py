"""Trusted additive closed wire. Appended only to the pinned launch program."""

MACS = ("02:52:41:52:07:01", "02:52:41:52:07:02")
IPS = (bytes((192, 0, 2, 21)), bytes((192, 0, 2, 22)))


def pair_args(arch, index, descriptor):
    check(type(index) is int and index in (0, 1), "peer")
    check(type(descriptor) is int and 3 <= descriptor <= 4095, "private descriptor")
    machine = profile(arch)
    device = "ne2k_isa,id=rar-nic,iobase=768,irq=5" if arch == "x86_64" else "virtio-net-device,id=rar-nic"
    return [arg.replace("/tmp/", f"/tmp/peer{index}/") for arg in machine] + [
        "-S", "-netdev", "socket,id=rar-net,fd=" + str(descriptor),
        "-device", device + ",mac=" + MACS[index] + ",netdev=rar-net,bootindex=-1"]


def inventory(arch, index, fd, text, status, properties):
    model = "ne2k_isa" if arch == "x86_64" else "virtio-net-device"
    check(status["running"] is False and status["status"] == "prelaunch", "stopped CPU")
    expected = (f"rar-nic: index=0,type=nic,model={model},macaddr={MACS[index]}\n"
                f" \\ rar-net: index=0,type=socket,socket: fd={fd} unix\n")
    check(text.replace("\r\n", "\n") == expected, "network inventory " + repr(text[:360]))
    wanted = dict(mac=MACS[index], netdev="rar-net", realized=True, bootindex=-1)
    if arch == "x86_64":
        wanted.update(iobase=768, irq=5)
    check(properties == wanted, "device properties")


def word(data, pos):
    return int.from_bytes(data[pos:pos+2], "big")


def checksum(data):
    n = sum(data[::2]) * 256 + sum(data[1::2])
    return (n & 65535) + (n >> 16) == 65535


def classify(index, frame):
    mac = bytes.fromhex(MACS[index].replace(":", ""))
    target = bytes.fromhex(MACS[1-index].replace(":", ""))
    broadcast = bytes([255])*6
    check(60 <= len(frame) <= 1514 and frame[6:12] == mac
          and frame[:6] in (target, broadcast), "ethernet envelope")
    check(not any(s in frame for s in (b"RARDROP0", b"RARGOT00", b"RARSIGN0",
          b"North pier walk", b"Meet by the jetty", b"Tide samples")), "clear application marker")
    if word(frame, 12) == 0x806:
        check(len(frame) == 60 and frame[14:20] == b"\x00\x01\x08\x00\x06\x04"
              and frame[22:28] == mac and frame[28:32] == IPS[index]
              and frame[38:42] == IPS[1-index], "ARP addresses")
        return "arp", None
    n = word(frame, 16)
    check(word(frame, 12) == 0x800 and frame[14] == 0x45 and word(frame, 20) & 0xbfff == 0
          and 28 <= n <= 1500 and len(frame) == max(60, 14+n)
          and checksum(frame[14:34]), "IPv4 envelope")
    body = frame[34:14+n]
    source, dest, proto = frame[26:30], frame[30:34], frame[23]
    if proto in (6,17):
        pseudo = frame[26:34] + bytes([0,proto]) + len(body).to_bytes(2, "big")
        check(checksum(pseudo+body), "transport checksum")
    if proto == 17:
        check(word(body,4) == len(body) and word(body,6) != 0, "UDP")
        if (word(body,0), word(body,2)) == ((68,67) if index == 0 else (67,68)):
            check(source in (IPS[index], bytes(4)) and dest in (IPS[1-index], bytes([255])*4)
                  and body[244:248] == b"\x63\x82\x53\x63", "addressing")
            return "dhcp", None
    check(source == IPS[index] and dest == IPS[1-index] and frame[:6] == target,
          "peer addresses")
    if proto == 1:
        check(body[0] == (8 if index == 0 else 0) and checksum(body), "ICMP echo")
        return "echo", None
    if proto == 17:
        check(word(body,2-2*index) == 53 and word(body,2*index) >= 49152, "resolver")
        return "dns", None
    check(proto == 6 and len(body) >= 20 and word(body,2*index) == 51012
          and word(body,2-2*index) == 9443, "service")
    offset = (body[12] >> 4)*4
    check(body[12]&15 == 0 and 20 <= offset <= len(body), "TCP payload")
    data = body[offset:]
    return "tcp", (int.from_bytes(body[4:8], "big"), len(data), digest(data))


class Relay:
    def __init__(self):
        self.summary = dict(frames=[0,0], octets=[0,0], packets=[
            dict.fromkeys(("arp","dhcp","echo","dns","tcp"), 0) for _ in range(2)],
            lost=0, duplicate=0, recovered=0, later=0)
        self.gap = None
        self.hasher = hashlib.sha256()

    def route(self, index, frame):
        kind, segment = classify(index, frame)
        info = self.summary
        info["packets"][index][kind] += 1
        info["frames"][index] += 1
        info["octets"][index] += len(frame)
        check(info["frames"][index] <= 2048 and info["octets"][index] <= 2097152,
              "wire budget")
        self.hasher.update(bytes([index]) + len(frame).to_bytes(2,"big") + frame)
        if index == 0 and segment and segment[1] >= 900:
            if self.gap is None:
                self.gap = segment
                info["lost"] += 1
                return 0
            if segment == self.gap:
                info["recovered"] += 1
            elif not info["recovered"]:
                info["later"] += 1
                if not info["duplicate"]:
                    info["duplicate"] += 1
                    return 2
        return 1

    def dispatch(self, index, endpoints):
        frame = endpoints[index].recv(1515)
        for _ in range(self.route(index, frame)):
            check(endpoints[1-index].send(frame) == len(frame), "relay send")

    def report(self):
        return dict(self.summary, sha256=self.hasher.hexdigest())


class Endpoint:
    def __init__(self, arch, index, blob, token, volume, pairing, local):
        self.arch = arch
        self.index = index
        self.home = Path(f"/tmp/peer{index}")
        self.home.mkdir(mode=0o700)
        self.control = str(self.home / "control.sock")
        with (self.home / "data.bin").open("xb") as f:
            f.truncate(8388608)
        if arch == "x86_64":
            (self.home / "boot.bin").write_bytes(blob)
            shutil.copyfile("/usr/share/OVMF/OVMF_VARS.fd", self.home / "vars.fd")
        else:
            (self.home / "input.bin").write_bytes(blob)
        self.events = [(b"RAR-LAB:READY", token.encode() + b"\n" + (b"L" if index == 0 else b"H"))]
        self.events.extend((f"RAR-LAB:VOLUME-{i}".encode(), volume[8*i:8*i+8].encode()+b"\n")
                           for i in range(4))
        for seed in (pairing, local):
            self.events.extend((b"RAR-LAB:SEED", seed[i:i+4].hex().encode()+b"\n")
                               for i in range(0,32,4))
        self.events.extend(((b"RAR-LAB:SHARED", b"Y"), (b"RAR-LAB:COMPLETE", None)))
        self.report = dict(episode=index+1, elapsed_ms=[], frames=[], complete=False)
        self.serial = bytearray()
        self.position = 0
        self.began = time.monotonic()
        self.held = None
        self.wire, child = socket.socketpair(socket.AF_UNIX, socket.SOCK_DGRAM)
        self.wire.setblocking(False)
        with child, (self.home / "qemu.log").open("xb") as log:
            self.fd = child.fileno()
            args = pair_args(arch, index, self.fd)
            self.report["argv"] = args
            self.proc = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                stderr=log, pass_fds=(self.fd,),
                env={"PATH":"/usr/bin:/bin", "LC_ALL":"C", "TMPDIR":str(self.home), "HOME":str(self.home)})

    def control_request(self, start):
        with socket.socket(socket.AF_UNIX) as q:
            q.settimeout(2)
            until = time.monotonic() + 4
            while self.proc.poll() is None and time.monotonic() < until:
                try:
                    q.connect(self.control)
                    break
                except (FileNotFoundError, ConnectionRefusedError):
                    select.select([],[],[],0.01)
            else:
                raise ValueError("QMP unavailable")
            with q.makefile("rb") as f:
                check("QMP" in json.loads(f.readline(8192)), "QMP greeting")

                def request(command, **kwargs):
                    msg = dict(execute=command)
                    if kwargs:
                        msg["arguments"] = kwargs
                    q.sendall(json.dumps(msg).encode()+b"\n")
                    for _ in range(10):
                        response = json.loads(f.readline(8192))
                        if "event" not in response:
                            check(set(response) == {"return"}, "QMP " + repr(response)[:192])
                            return response["return"]
                    raise ValueError("event flood")

                request("qmp_capabilities")
                if start:
                    check(self.report.get("inventory") is True, "unverified NIC")
                    request("cont")
                else:
                    text = request("human-monitor-command", **{"command-line":"info network"})
                    keys = ["mac","netdev","realized","bootindex"]
                    if self.arch == "x86_64":
                        keys += ["iobase","irq"]
                    props = {key:request("qom-get", path="/machine/peripheral/rar-nic", property=key)
                             for key in keys}
                    inventory(self.arch, self.index, self.fd, text, request("query-status"), props)
                    self.report.update(inventory=True, nic=props, network=text.replace("\r\n","\n"))

    def write(self, data):
        check(1 <= len(data) <= 10, "input limit")
        self.proc.stdin.write(data)
        self.proc.stdin.flush()

    def process(self):
        chunk = os.read(self.proc.stdout.fileno(),4096)
        check(bool(chunk), "serial EOF")
        self.serial.extend(chunk)
        check(len(self.serial) <= 65536, "serial cap")
        while (newline := self.serial.find(b"\n",self.position)) != -1:
            line = bytes(self.serial[self.position:newline]).rstrip(b"\r")
            self.position = newline+1
            check(b"RAR-PANIC:" not in line, "guest panic")
            if not line.startswith(b"RAR-LAB:"):
                continue
            check(self.events and self.held is None, "premature event")
            trigger, reply = self.events.pop(0)
            check(line == trigger, "unexpected event")
            self.report["elapsed_ms"].append(round(1000*(time.monotonic()-self.began)))
            if reply is None:
                self.report["complete"] = True
            elif trigger == b"RAR-LAB:READY":
                self.held = reply
            else:
                if trigger == b"RAR-LAB:SHARED":
                    self.report["frames"].append(capture(20+self.index,self.control))
                self.write(reply)

    def stop(self):
        self.wire.close()
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(2)
            except subprocess.TimeoutExpired:
                self.proc.kill()
        self.report["status"] = self.proc.wait(2)
        self.serial.extend(self.proc.stdout.read(65537))
        check(len(self.serial) <= 65536, "serial total")
        if b"RAR-PANIC:" in self.serial or self.serial[self.position:].strip():
            self.report["complete"] = False
        with (self.home / "qemu.log").open("rb") as f:
            err = f.read(65537)
        check(len(err) <= 65536, "diagnostic cap")
        self.report.update(serial=base64.b64encode(self.serial).decode(), stderr=err.decode(errors="replace"),
                           seconds=round(time.monotonic()-self.began,3),
                           disk=digest((self.home / "data.bin").read_bytes()))


def closed_link(peers, relay):
    for vm in peers:
        vm.control_request(False)
    for vm in reversed(peers):
        vm.control_request(True)
    serial = [vm.proc.stdout for vm in peers]
    wire = [vm.wire for vm in peers]
    end = peers[0].began+40
    high = 0
    while time.monotonic() < end:
        rss = 0
        for pid in (os.getpid(),peers[0].proc.pid,peers[1].proc.pid):
            for line in Path(f"/proc/{pid}/status").read_text().splitlines():
                if line.startswith("VmRSS:"):
                    rss += int(line.split()[1])
        high = max(high,rss)
        check(high < 1700*1024, "pair resident memory")
        for active in select.select(serial+wire, [], [], 0.05)[0]:
            if active in serial:
                peers[serial.index(active)].process()
            else:
                relay.dispatch(wire.index(active), wire)
        if all(vm.held is not None for vm in peers):
            for vm in reversed(peers):
                vm.write(vm.held)
                vm.held = None
        if all(vm.report["complete"] for vm in peers):
            peers[0].report["resident_kib"] = high
            return
    raise ValueError("pair deadline")


def pair(arch, split, expected, tokens, volumes):
    resource.setrlimit(resource.RLIMIT_AS,(1280*1024**2,)*2)
    check(arch in ("x86_64","arm64") and 1024 <= split <= 16777216, "pair input")
    check(len(tokens) == 3 and len(set(tokens)) == 3
          and all(re.fullmatch("[0-9a-f]{8}",v) for v in tokens), "challenges")
    check(len(volumes) == 2 and len(set(volumes)) == 2
          and all(re.fullmatch("[0-9a-f]{32}",v) for v in volumes), "two volumes")
    isas = [arch,"arm64" if arch == "x86_64" else "x86_64"]
    data = sys.stdin.buffer.read(20971521)
    check(len(data) <= 20971520, "two artifacts")
    blobs = [data[:split], data[split:]]
    for args in zip(isas, blobs, expected, strict=True):
        artifact(*args)
    seeds = [os.urandom(32) for _ in range(3)]
    check(len(set(seeds+[bytes(32)])) == 4, "fresh secrets")
    relay = Relay()
    peers = []
    passed = False
    try:
        for i in range(2):
            peers.append(Endpoint(isas[i],i,blobs[i],tokens[i],volumes[i],seeds[0],seeds[i+1]))
        closed_link(peers, relay)
        passed = True
    except Exception as exc:
        print("RAR-LAB:pair failure", type(exc).__name__, str(exc)[:512], file=sys.stderr)
    finally:
        for vm in peers:
            vm.stop()
    check(len(peers) == 2, "two guests")
    results = [vm.report for vm in peers]
    results[0]["wire"] = relay.report()
    if passed and all(r["complete"] and r["status"] == 0 for r in results):
        Path("/tmp/input.bin").write_bytes(blobs[1])
        shutil.copyfile("/tmp/peer1/data.bin", "/tmp/data.bin")
        results.append(boot(isas[1],"paired_read",tokens[2].encode(),3,volumes[1].encode()))
    output = json.dumps(results)
    check(all(s.hex() not in output and all(s.hex().encode() not in vm.serial for vm in peers)
              for s in seeds), "pair seed disclosed")
    print(output)
