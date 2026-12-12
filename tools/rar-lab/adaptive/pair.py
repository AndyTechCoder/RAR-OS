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
          b"RARASK01", b"RARYES01", b"RARNO001", b"RAR receipt ",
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


PAIRED_CASES = ("pair", "offline", "decline", "silent", "unpaired", "lostreceipt",
                "localtimeout", "offertimeout")


class Relay:
    def __init__(self, scenario="pair"):
        check(scenario in PAIRED_CASES, "unknown link case")
        self.scenario = scenario
        self.released = False
        self.saved = False
        self.summary = dict(frames=[0,0], octets=[0,0], packets=[
            dict.fromkeys(("arp","dhcp","echo","dns","tcp"), 0) for _ in range(2)],
            lost=0, duplicate=0, recovered=0, later=0, withheld=[0,0], large=0)
        self.gap = None
        self.hasher = hashlib.sha256()

    def authorize(self):
        check(self.scenario not in ("offline","localtimeout") and not self.released, "invalid link release")
        self.released = True

    def decide(self, reply):
        check(self.released and not self.saved and self.scenario in ("pair","lostreceipt","decline")
              and reply==bytes([84,7,84 if self.scenario=="decline" else 230,0,137,1]),
              "invalid copy decision")

    def fence(self, index):
        check(index == 1 and self.scenario in ("pair", "lostreceipt") and
              self.released and not self.saved, "commit fence")
        self.saved = True

    def route(self, index, frame):
        check(self.released and type(index) is int and index in (0,1), "frame before local approvals")
        kind, segment = classify(index, frame)
        info = self.summary
        info["packets"][index][kind] += 1
        info["frames"][index] += 1
        info["octets"][index] += len(frame)
        check(info["frames"][index] <= 2048 and info["octets"][index] <= 2097152,
              "wire budget")
        self.hasher.update(bytes([index]) + len(frame).to_bytes(2,"big") + frame)
        if self.scenario == "silent" or (
                self.scenario == "lostreceipt" and index == 1 and self.saved):
            info["withheld"][index] += 1
            return 0
        if index == 0 and segment and segment[1] >= 900:
            info["large"] += 1
            check(self.scenario in ("pair", "lostreceipt"), "unapproved body")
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
        return dict(self.summary, sha256=self.hasher.hexdigest(),
                    authorized=self.released, fence=self.saved)



def exchanges(index, scenario, token, volume, pairing, local, from_notes=False):
    """The caller supplies only independently generated lab challenges."""
    check(scenario in PAIRED_CASES and type(index) is int and index in (0,1), "case")
    check(re.fullmatch("[0-9a-f]{8}",token) and re.fullmatch("[0-9a-f]{32}",volume), "fixture")
    check(type(pairing) is bytes and type(local) is bytes and len(pairing)==len(local)==32
          and len({pairing,local,bytes(32)})==3, "key lengths")
    script = []
    def step(name, data, capture=False, join=False):
        check(data is None or type(data) is bytes and 1<=len(data)<=10, "invalid packet")
        script.append((b"RAR-LAB:"+name, data, capture, join))

    def point(op, seq, x, y):
        return op + bytes([seq]) + x.to_bytes(2,"little") + y.to_bytes(2,"little")

    check(type(from_notes) is bool and (not from_notes or scenario in ("pair","decline","offline")),
          "native note case")
    mode = (b"U" if from_notes else b"L") if index==0 else b"H"
    step(b"READY", token.encode()+b"\n"+mode,join=True)
    for i in range(4):
        step(f"VOLUME-{i}".encode(),volume[8*i:8*i+8].encode()+b"\n")
    offline = scenario in ("offline","localtimeout")
    if from_notes and index==0:
        step(b"CHOOSE",point(b"T",1,12 if offline else 266,70),True)
        if not offline:
            # An old tap sent to the real positive button must be refused.
            step(b"LOCAL",point(b"T",1,230,393),True)
            step(b"DECISION",point(b"T",2,230,393))
    elif scenario == "localtimeout":
        step(b"LOCAL",None,True)
    elif index==0:
        step(b"LOCAL",point(b"T",1,84 if offline else 230,393),True)
    else:
        step(b"LOCAL",b"D\x01\x02\x80\x02\xe0\x01\x06",True)
        step(b"DECISION",point(b"T",1,230,393),True)  # invalidated on dock
        step(b"DECISION",b"C\x02\x02" if offline else b"C\x02\x03")
        if not offline:
            step(b"DECISION",b"C\x03\x01",True)
    if not offline:
        for n,seed in enumerate((pairing,local)):
            for i in range(0,32,4):
                step(b"SEED",seed[i:i+4].hex().encode()+b"\n",join=(n==0 and i==0))
    if index==1 and scenario=="offertimeout":
        step(b"OFFER",None,True)
    elif index==1 and scenario in ("pair","decline","lostreceipt"):
        step(b"OFFER",b"C\x03\x01",True)  # old grant action must not save
        step(b"DECISION",point(b"P",5,390,393))
        step(b"DECISION",b"U\x06\x02\x01",True)
        step(b"DECISION",point(b"T",7,84 if scenario=="decline" else 230,393),True)
        if scenario!="decline":
            step(b"FENCE",b"Y")
    step(b"SHARED" if scenario=="pair" else b"OUTCOME",b"Y",True)
    step(b"COMPLETE",None)
    check(len(script)<=40 and sum(int(row[2]) for row in script)<=7, "review limit")
    return script


class Endpoint:
    def __init__(self, arch, index, blob, token, volume, pairing, local, scenario, source=None):
        self.arch = arch
        self.index = index
        self.home = Path(f"/tmp/peer{index}")
        self.home.mkdir(mode=0o700)
        self.control = str(self.home / "control.sock")
        with (self.home / "data.bin").open("xb") as f:
            if index==0 and source is not None:
                # Snapshot only after the offline writer process has exited.
                with Path("/tmp/data.bin").open("rb") as old:
                    original = old.read(8388609)
                check(len(original)==8388608 and digest(original)==source, "sender disk")
                f.write(original)
            else:
                f.truncate(8388608)
        if arch == "x86_64":
            (self.home / "boot.bin").write_bytes(blob)
            shutil.copyfile("/usr/share/OVMF/OVMF_VARS.fd", self.home / "vars.fd")
        else:
            (self.home / "input.bin").write_bytes(blob)
        self.events = exchanges(index, scenario, token, volume, pairing, local, source is not None)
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

    def process(self, relay):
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
            trigger, reply, snapshot, join = self.events.pop(0)
            check(line == trigger, "unexpected event")
            self.report["elapsed_ms"].append(round(1000*(time.monotonic()-self.began)))
            if snapshot:
                frames = self.report["frames"]
                check(len(frames)<7, "excess review captures")
                frames.append(capture(20+10*self.index+len(frames),self.control))
            if reply is None:
                if trigger==b"RAR-LAB:COMPLETE":
                    check(not self.events, "incomplete review")
                    self.report["complete"] = True
                else:
                    # Withhold input at exactly the selected review. The
                    # native guest, not the relay, must enforce its timer.
                    check(trigger in (b"RAR-LAB:LOCAL",b"RAR-LAB:OFFER") and
                          self.events[0][0]==b"RAR-LAB:OUTCOME","unexpected pause")
            elif join:
                self.held = (trigger, reply)
            else:
                if self.index==1 and trigger==b"RAR-LAB:DECISION" and reply.startswith(b"T\x07"):
                    relay.decide(reply)
                if trigger == b"RAR-LAB:FENCE":
                    relay.fence(self.index)
                self.write(reply)

    def stop(self):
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
                peers[serial.index(active)].process(relay)
            else:
                relay.dispatch(wire.index(active), wire)
        if all(vm.held is not None for vm in peers):
            check(peers[0].held[0] == peers[1].held[0], "inconsistent barriers")
            if peers[0].held[0] == b"RAR-LAB:SEED":
                relay.authorize()
            for vm in reversed(peers):
                vm.write(vm.held[1])
                vm.held = None
        if all(vm.report["complete"] for vm in peers):
            peers[0].report["resident_kib"] = high
            return
    raise ValueError("pair deadline")


def check_quiet(wires):
    # VM processes have already exited. Every socket is nonblocking.
    # Even one late datagram invalidates frame accounting.
    for sock in wires:
        check(sock.getblocking() is False, "blocking relay end")
        try:
            sock.recv(1515)
        except BlockingIOError:
            continue
        raise ValueError("unexpected queued frame after completion")


def pair(arch, split, expected, tokens, volumes, scenario):
    check(scenario in PAIRED_CASES, 'pair scenario')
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
    results = paired_guests(isas,blobs,tokens,volumes,scenario,Relay(scenario))
    print(json.dumps(results))


def paired_guests(isas, blobs, tokens, volumes, scenario, relay, source=None):
    seeds = [os.urandom(32) for _ in range(4)]
    check(len(set(seeds+[bytes(32)])) == 5, "fresh secrets")
    peers = []
    passed = False
    try:
        for i in range(2):
            pairing = seeds[3] if i==1 and scenario=="unpaired" else seeds[0]
            peers.append(Endpoint(isas[i],i,blobs[i],tokens[i],volumes[i],pairing,seeds[i+1],scenario,source))
        closed_link(peers, relay)
        passed = True
    except Exception as exc:
        print("RAR-LAB:pair failure", type(exc).__name__, str(exc)[:512], file=sys.stderr)
    finally:
        try:
            for vm in peers:
                vm.stop()
            if passed:
                check_quiet([vm.wire for vm in peers])
        finally:
            for vm in peers:
                vm.wire.close()
    check(len(peers) == 2, "two guests")
    results = [vm.report for vm in peers]
    results[0]["wire"] = dict(relay.report(),quiescent=passed)
    if passed and all(r["complete"] and r["status"] == 0 for r in results):
        Path("/tmp/input.bin").write_bytes(blobs[1])
        shutil.copyfile("/tmp/peer1/data.bin", "/tmp/data.bin")
        reader = "paired_read" if scenario in ("pair","lostreceipt") else "empty_read"
        results.append(boot(isas[1],reader,tokens[2].encode(),3,volumes[1].encode()))
    output = json.dumps(results)
    check(all(s.hex() not in output and all(s.hex().encode() not in vm.serial for vm in peers)
              for s in seeds), "pair seed disclosed")
    return results
