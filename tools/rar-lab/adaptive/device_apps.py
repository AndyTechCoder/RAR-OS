"""Two foreground-only studies with a private virtual keyboard and mouse.

The controller derives the typed challenge. Device input always travels
over the private QMP socket. Only compact-panel gestures, the two display
transitions, the volume and test barriers use the serial connector.
"""
import hashlib


def typing_frames(kind, token, episode):
    if (kind not in ("keys", "type") or type(token) is not bytes or len(token) != 8
            or any(c not in b"0123456789abcdef" for c in token)
            or type(episode) is not int or episode not in (1, 2)):
        raise ValueError("device session")
    challenge = hashlib.sha256(b"RAR input " + token).hexdigest()[:8]
    pack = kind == "keys"
    body = "I" if pack else "C"
    mark = body if episode == 1 else body.lower()
    actions, names, pages, opens = [], {}, ["."], {}
    wide = False

    def capture(name):
        if len(actions) in names or name in names.values() or not name.isalpha():
            raise ValueError("ambiguous capture")
        names[len(actions)] = name

    def panel(op, data, page, stale=False):
        if (op not in (b"T", b"I", b"D", b"U", b"S") or wide != (op == b"U")
                or not 1 <= len(pages) < 96 or len(data) > 9):
            raise ValueError("connector")
        actions.append(op + bytes([len(pages)-int(stale)]) + data)
        if not stale and op != b"S":
            pages.append(page)

    def tap(x, y, page, stale=False):
        if not (0 <= x < 320 and 0 <= y < 480):
            raise ValueError("touch")
        panel(b"T", x.to_bytes(2, "little")+y.to_bytes(2, "little"), page, stale)

    def touch(text):
        raw = text.encode("utf-8")
        panel(b"I", bytes([len(raw)])+raw, mark)

    def start(code, retry=False):
        if pack:
            tap(273, 318, "?")
        else:
            tap(100, 297, "?")
        if code.islower():
            tap(220, 222, "?")
        if retry:
            tap(225, 334, "?", True)
            capture("consent")
        tap(225, 334, code)
        opens[len(pages)-1] = (code, 3)

    def device(event, action, report):
        if not wide or type(action) is not bool:
            raise ValueError("wrong input source")
        actions.append(([event], action, report))
        if action:
            pages.append(mark)

    def edge(key, down, active=True, index=None):
        if (key not in ("shift", "ctrl", "delete", "ret", "left", "right", "spc", "esc")
                and not (len(key) == 1 and key in "abcdefghijklmnopqrstuvwxyz0123456789")):
            raise ValueError("keyboard")
        value = {"type": "qcode", "data": key}
        name = key if index is None else str(index) + "@" + key
        device({"type": "key", "data": {"key": value, "down": down}},
               down and active and key not in ("shift", "ctrl"),
               ("+" if down else "-") + name)

    def key(name, active=True):
        edge(name, True, active)
        edge(name, False)

    def text(value):
        for char in value:
            if char.isupper():
                edge("shift", True)
            key("spc" if char == " " else char.lower())
            if char.isupper():
                edge("shift", False)

    def proof():
        for i, code in enumerate(challenge):
            edge(code, True, index=i)
            edge(code, False, index=i)

    def chord(modifier, name, hold=False):
        edge(modifier, True)
        key(name)
        if not hold:
            edge(modifier, False)

    def move(axis, *deltas):
        for delta in deltas:
            if axis not in ("x", "y") or not 1 <= abs(delta) <= 32:
                raise ValueError("relative pointer")
            device({"type": "rel", "data": {"axis": axis, "value": delta}},
                   True, axis+str(delta))

    def button(down, cancelled=False):
        device({"type": "btn", "data": {"button": "left", "down": down}},
               not down and not cancelled, "press" if down else "release")

    def click():
        button(True)
        button(False)

    if pack:
        tap(254, 153, ".")
    start(mark, episode == 1)
    if not pack and episode == 1:
        touch("Café ")
    capture("compact")
    panel(b"D", bytes([2, 128, 2, 224, 1, 6]), mark)
    wide = True
    capture("dock")
    if pack and episode == 1:
        move("y", -20)
        button(True)
        move("y", 32, 32, -32, -32)
        button(False, cancelled=True)
        capture("cancelled")
        click()
        capture("packed")
        move("x", *([32]*6))
        move("y", 32, 24)
        click()
        capture("field")
        text("Tea ")
        proof()
        chord("shift", "left", hold=True)
        capture("selection")
        move("x", 31)
        move("y", 32, 32, 6)
        button(True)
    elif pack:
        key("delete", False)  # Never EOF.
        text("toggle 3")
        key("ret")
        capture("toggled")
        text("name 1 Bag ")
        proof()
        capture("line")
        key("ret")
        capture("changed")
        text("shxow")
        key("left")
        key("left")
        key("left")
        key("delete")
        capture("corrected")
        edge("shift", True)
    else:
        if episode == 2:
            chord("ctrl", "right")
            key("spc")
        proof()
        capture("typed")
        chord("shift", "left")
        capture("selection")
        key("right")
        move("y", 32 if episode == 1 else -16)
        button(True)
        move("y", -32, 32)
        button(False, cancelled=True)
        capture("cancelled")
        click()
        capture("saved")
        key("esc")  # Pocket card Back, only on its read-only preview.
        move("y", -32, -32)
        click()
        chord("ctrl", "right")
        if episode == 2:
            chord("shift", "left", hold=True)
        else:
            edge("shift", True)
    capture("held")
    panel(b"U", bytes([2, 1]), mark)
    wide = False
    capture("returned")
    if pack:
        tap(108, 375, mark)
        tap(289, 456, mark)
    else:
        touch("!" if episode == 1 else "✓")
        tap(160, 336 if episode == 1 else 183, mark)
    capture("committed")
    tap(48, 448, ".")
    if episode == 2:
        start(body)
        capture("again")
        tap(48, 448, ".")
    panel(b"S", b"", ".")
    if len(actions) > 96 or len(names) > 12 or len(pages) > 80:
        raise ValueError("gesture budget")
    return actions, names, "".join(pages), opens


def typing_fixture(kind):
    lines = []
    for n, token in enumerate([b"feedc0de", b"decafbad"], 1):
        actions, names, pages, _ = typing_frames(kind, token, n)
        lines.append(pages)
        for i, packet in enumerate(actions):
            if type(packet) is tuple:
                value = (":" if packet[1] else "~") + packet[2]
            else:
                value = packet.hex()
            lines.append(value + " " + names.get(i, "-"))
    return "\n".join(lines)+"\n"
