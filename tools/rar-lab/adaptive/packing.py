"""Two bounded offline checklist exercises on a private data volume.

The launcher never interprets program output. Each episode receives a
different short synthetic challenge. The second gets no copy of the first.
"""


def pack_frames(token, episode):
    if (type(episode) is not int or episode not in (1, 2)
            or type(token) is not bytes or len(token) != 8
            or any(c not in b"0123456789abcdef" for c in token)):
        raise ValueError("challenge")
    events, names, pages, opens = [], {}, ["."], {}
    wide = False

    def frame(op, data, mark, stale=False):
        n = len(pages)
        if not 1 <= n <= 95 or len(data) > 9:
            raise ValueError("connector")
        events.append(op+bytes([n-int(stale)])+data)
        if not stale and op != b"S":
            pages.append(mark)

    def capture(name):
        if len(events) in names or name in names.values():
            raise ValueError("duplicate frame")
        names[len(events)] = name

    def tap(x, y, mark, *, stale=False):
        if not (0 <= x < (640 if wide else 320) and 0 <= y < 480):
            raise ValueError("position")
        frame(b"B" if wide else b"T", x.to_bytes(2, "little")+y.to_bytes(2, "little"), mark, stale)

    def key(n, mark):
        if not wide:
            raise ValueError("keyboard")
        frame(b"C", bytes([n]), mark)

    def text(data, mark):
        if not 1 <= len(data) <= 8:
            raise ValueError("text")
        frame(b"K" if wide else b"I", bytes([len(data)])+data, mark)

    def switch(mark):
        nonlocal wide
        if wide:
            frame(b"U", bytes([2, 1]), mark)
        else:
            frame(b"D", bytes([2, 128, 2, 224, 1, 6]), mark)
        wide = not wide

    def start(mark, deny=False, update=False):
        sheet = "^" if update else "?"
        tap(160 if update else 273, 450 if update else 318, sheet)
        if mark.islower():
            tap(220, 222, sheet)
        if deny:
            tap(217, 272, sheet)
        if update:
            capture("review")
        tap(225, 334, mark)
        opens[len(pages)-1] = (mark, 1 if deny else 3)

    tap(254, 153, ".")
    if episode == 1:
        capture("collection")
        start("I", deny=True)
        capture("denied")
        tap(48, 448, ".")
        start("I")
        capture("list")
        tap(76, 204, "I")
        tap(76, 204, "I", stale=True)
        capture("checked")
        tap(278, 284, "I")
        text("Café ".encode(), "I")
        text(token, "I")
        capture("touch")
        switch("I")
        key(21, "I")
        frame(b"Z", bytes([125]), "I")
        capture("selected")
        key(8, "I")  # The pending rename prevents an upgrade.
        key(19, "-")
        key(1, "I")
        switch("I")
        tap(48, 448, "!")
        capture("draft")
        tap(80, 314, "I")
        tap(108, 375, "I")
        tap(289, 456, "I")  # Trusted keyboard Save.
        capture("saved")
        tap(278, 374, "I")
        text(b"skip", "I")
        tap(259, 82, "I")  # Cancel this edit.
        start("O", update=True)
        capture("updated")
        tap(80, 284, "O")
        switch("O")
        capture("wide")
        key(2, ".")
        switch(".")
        start("o")
        capture("terminal")
        tap(48, 448, ".")
    else:
        start("o", deny=True)
        tap(48, 448, ".")
        start("o")
        capture("reopened")
        switch("o")
        text(b"toggle 9", "o")
        key(1, "o")
        capture("invalid")
        text(b"toggle 3", "o")
        key(1, "o")
        text(b"name 1 ", "o")
        text(b"Boots ", "o")
        text(token, "o")
        capture("original")
        key(1, "o")
        capture("all")
        text(b"quit", "o")
        key(1, "o")
        capture("closed")
        key(2, ".")
        switch(".")
        start("O")
        capture("returned")
        switch("O")
        key(3, "O")
        capture("desktop")
        key(1, "O")
        key(2, ".")
        switch(".")
        start("o")
        capture("confirmed")
        tap(48, 448, ".")
    frame(b"S", b"", ".")
    return events, names, "".join(pages), opens


def pack_fixture():
    lines = []
    for n, token in enumerate([b"feedc0de", b"decafbad"], 1):
        events, names, pages, _ = pack_frames(token, n)
        lines.append(pages)
        lines.extend(event.hex()+" "+names.get(i,"-") for i, event in enumerate(events))
    return "\n".join(lines)+"\n"
