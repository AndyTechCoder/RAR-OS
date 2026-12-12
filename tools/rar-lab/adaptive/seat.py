"""Closed virtual keyboard and relative mouse test. No host input path."""
import hashlib


def seat_frames(nonce):
    if (type(nonce) is not bytes or len(nonce) != 8 or
            any(c not in b"0123456789abcdef" for c in nonce)):
        raise ValueError("keyboard challenge")
    code = hashlib.sha256(b"RAR seat " + nonce).hexdigest()[:8]
    commands, expected, names = [], [], {}

    def mark(name):
        if name in names.values() or len(commands) in names:
            raise ValueError("duplicate barrier")
        names[len(commands)] = name

    def add(event, meaning):
        commands.append([event])
        expected.append(meaning)

    def key(name, down):
        if name not in ("shift", "shift_r", "spc", "backspace", "left", "right",
                        "tab", "esc", "r", "x", "7", "1") and not (
                len(name) == 1 and name in "0123456789abcdef"):
            raise ValueError("keyboard position")
        value = {"type": "qcode", "data": name}
        add({"type": "key", "data": {"key": value, "down": down}},
            ("make " if down else "break ") + name)

    def tap(name):
        key(name, True)
        key(name, False)

    def move(axis, delta):
        if axis not in ("x","y") or not 1 <= abs(delta) <= 32:
            raise ValueError("relative value")
        add({"type":"rel", "data":{"axis":axis, "value":delta}},
            "move " + axis + " " + str(delta))

    def button(down):
        add({"type":"btn", "data":{"button":"left","down":down}},
            "press" if down else "release")

    mark("docked")
    key("shift", True)
    tap("r")
    key("shift", False)
    # A six-report burst has at most nine consecutive set 2 bytes.
    burst = len(commands)
    for k in ("a","r","x"):
        tap(k)
    commands[burst] = [cmd[0] for cmd in commands[burst:]]
    for i in range(burst+1,len(commands)):
        commands[i] = []
    for k in ("backspace","spc","7","spc"):
        tap(k)
    for k in code:
        tap(k)
    mark("typed")
    key("shift_r", True)
    tap("left")
    key("shift_r", False)
    mark("selected")
    tap("right")
    tap("tab")
    mark("focus")
    tap("esc")
    # From the centre of the display to Save on the current toolbar.
    for value in [32]*8+[8]:
        move("x", value)
    for value in [-32]*5+[-16]:
        move("y", value)
    mark("target")
    button(True)
    move("x",-32)
    move("y",16)
    button(False)
    mark("cancelled")
    move("x",32)
    move("y",-16)
    button(True)
    button(False)
    mark("saved")
    key("shift",True)
    tap("1")
    key("shift",False)
    button(True)
    # Undock while held. No further QMP inputs in this boot.
    mark("held")
    if (len(commands) > 96 or len(names) != 8 or
            any(len(seq) > 6 or (not seq and i in names)
                for i,seq in enumerate(commands))):
        raise ValueError("input bound")
    fixture = "".join(names.get(i,"-") + " " + item + "\n"
                      for i,item in enumerate(expected)) + names[len(commands)] + " stop\n"
    return commands,names,fixture


def seat_submit(events):
    """Only called on trusted steps from seat_frames in the private VM."""
    check(type(events) is list and 1 <= len(events) <= 6, "input count")
    request = {"execute":"input-send-event", "arguments":{"events":events}}
    with socket.socket(socket.AF_UNIX) as q:
        q.settimeout(2)
        q.connect("/tmp/control.sock")
        with q.makefile("rb") as stream:
            check("QMP" in json.loads(stream.readline(8192)), "input greeting")
            for command in [{"execute":"qmp_capabilities"}, request]:
                data = json.dumps(command).encode("ascii")
                check(len(data) < 1024, "input size")
                q.sendall(data+b"\n")
                for _ in range(10):
                    msg = json.loads(stream.readline(8192))
                    if "event" not in msg:
                        check(msg == {"return": {}}, "input response")
                        break
                else:
                    raise ValueError("input event flood")
