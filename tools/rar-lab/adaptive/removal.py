"""One isolated board, two immutable boot artifacts, one synthetic disk."""


def removal_frames(token, episode, clients=False):
    if not isinstance(token, bytes) or len(token) != 8 or any(c not in b"0123456789abcdef" for c in token):
        raise ValueError("challenge")
    events = []
    views = {}

    def coords(x, y):
        return x.to_bytes(2, "little") + y.to_bytes(2, "little")

    def send(op, data=b"", epoch=None):
        event = op + bytes([len(events) + 1 if epoch is None else epoch]) + data
        if not 2 <= len(event) <= 11:
            raise ValueError("event")
        events.append(event)

    def see(name):
        if len(events) in views or name in views.values():
            raise ValueError("capture")
        views[len(events)] = name

    dock = bytes([2, 128, 2, 224, 1, 6])
    if episode == 1:
        if clients:
            see("catalog")
            send(b"T", coords(281, 94))  # Native calculator
            send(b"T", coords(50, 207))  # 7
            send(b"T", coords(269, 207))  # multiply
            see("factor")
            send(b"T", coords(123, 323))  # 2
            send(b"T", coords(269, 381))  # equals
            send(b"T", coords(293, 448))  # library
        send(b"T", coords(100, 197))  # Trail
        send(b"T", coords(251, 271))  # notifications
        send(b"T", coords(251, 321))  # approximate location
        see("review")
        send(b"T", coords(225, 384))
        see("trail")
        send(b"T", coords(160, 337))
        send(b"T", coords(160, 337))  # dismiss
        send(b"D", dock)
        send(b"B", coords(319, 444))  # signed update
        send(b"B", coords(437, 271))  # revoke notices
        see("upgrade")
        send(b"B", coords(404, 384))
        send(b"C", b"\x01")
        send(b"U", b"\x02\x01")
        see("updated")
        send(b"T", coords(48, 448))
        if clients:
            send(b"T", coords(281, 94))
            see("retained")
            send(b"T", coords(293, 448))
        send(b"S")
    elif episode == 2 and clients:
        see("opening")
        for phase, x in enumerate((20, 102, 102)):
            send(b"G", bytes([1, 0, phase]) + coords(x, 202), 1)
        see("selected")
        send(b"T", coords(288, 448), 1)
        see("clear")
        for x, y in [(50, 207), (269, 149), (50, 381), (269, 381)]:
            send(b"T", coords(x, y), 1)
        see("division")
        for x, y in [(50, 149), (50, 323), (123, 323), (196, 323), (269, 207)]:
            send(b"T", coords(x, y), 1)
        send(b"D", dock, 1)
        see("docked")
        operand = str(10000 + int(token, 16) % 90000).encode("ascii")
        send(b"K", b"\x05" + operand, 2)
        send(b"C", b"\x01", 2)  # Enter
        see("product")
        send(b"B", coords(543, 69), 2)  # Insert in Notes
        send(b"C", b"\x06", 2)  # Undo
        see("restored")
        send(b"C", b"\x07", 2)  # Redo
        send(b"C", b"\x08", 2)  # Save
        see("saved")
        send(b"C", b"\x23", 2)  # Switch to calculator
        send(b"K", b"\x08c12+50%=", 2)
        see("percent")
        send(b"C", b"\x22", 2)  # Settings
        send(b"B", coords(401, 155), 2)  # Ink
        send(b"B", coords(401, 258), 2)  # Larger text
        send(b"C", b"\x08", 2)
        send(b"C", b"\x23", 2)
        send(b"U", b"\x02\x01", 2)
        send(b"Z", bytes([125]), 3)
        see("large")
        send(b"S", epoch=4)
    elif episode == 2:
        see("opening")
        for phase, x in enumerate((20, 102, 102)):
            send(b"G", bytes([1, 0, phase]) + coords(x, 202), 1)
        see("selected")
        send(b"D", dock, 1)
        see("docked")
        send(b"C", bytes([29]), 2)  # copy
        send(b"C", bytes([15]), 2)  # end
        send(b"K", b"\x03 / ", 2)
        send(b"C", bytes([30]), 2)  # paste
        see("pasted")
        send(b"K", b"\x01 ", 2)
        send(b"K", b"\x08" + token, 2)
        send(b"C", bytes([8]), 2)
        see("saved")
        send(b"U", b"\x02\x01", 2)
        send(b"Z", bytes([110]), 3)
        see("compact")
        send(b"S", epoch=4)
    elif episode == 3:
        send(b"T", coords(100, 197))
        send(b"T", coords(220, 172))  # original runtime, no location or notices
        see("fresh")
        send(b"T", coords(225, 384))
        see("prior")
        send(b"T", coords(155, 189))
        see("advanced")
        send(b"T", coords(48, 448))
        if clients:
            send(b"T", coords(281, 94))
            see("cleared")
            send(b"T", coords(293, 448))
        send(b"S")
    else:
        raise ValueError("episode")
    return events, views


def removal(arch, split, expected, tokens, volume, clients=False):
    check(type(clients) is bool, "native client profile")
    check(arch in ("arm64", "x86_64") and 1024 <= split <= 16777216, "removal input")
    check(len(tokens) == len(set(tokens)) == 3 and
          all(re.fullmatch("[0-9a-f]{8}", t) for t in tokens), "boot challenges")
    check(re.fullmatch("[0-9a-f]{32}", volume), "volume fixture")
    resource.setrlimit(resource.RLIMIT_AS, (1536 * 1024**2,) * 2)
    optional = sys.stdin.buffer.read(split)
    native = sys.stdin.buffer.read(16777217)
    check(len(optional) == split and 1024 <= len(native) <= 16777216 and optional != native,
          "boot artifacts")
    for blob, checksum in zip((optional, native), expected, strict=True):
        artifact(arch, blob, checksum)
    mib = 1024*1024
    disk = Path("/tmp/data.bin")
    with disk.open("xb") as f:
        f.truncate(8*mib)
    results = []
    for episode, token in enumerate(tokens, start=1):
        # The VM is already gone before selecting the next boot image.
        blob = native if episode == 2 else optional
        Path("/tmp/input.bin").write_bytes(blob)
        result = boot(arch, "clients" if clients else "removal", token.encode(), episode, volume.encode())
        results.append(result)
        if not result["complete"]:
            break
        data = disk.read_bytes()
        check(len(data) == 8*mib and digest(data) == result["disk"], "disk identity")
        docs = data[:2*mib] + data[4*mib:6*mib]
        apps = data[2*mib:4*mib] + data[6*mib:]
        check(any(docs) and any(apps), "both volumes provisioned")
        if episode == 1:
            original = docs, apps
        if episode == 2:
            check(original[0] != docs and original[1] == apps, "inert application data")
        result.update(artifact=digest(blob), documents=digest(docs), applications=digest(apps))
    print(json.dumps(results))
