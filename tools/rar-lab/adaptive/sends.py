"""Closed trace for ACTION_SEND, consent and independent Notes readback.

The launcher supplies exactly one printable challenge per boot. No reply
chooses commands, addresses, filenames, gestures or a destination.
"""


def send_frames(token, episode):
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
        frame(b"B" if wide else b"T", x.to_bytes(2,"little")+y.to_bytes(2,"little"), mark, stale)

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
            frame(b"U", bytes([2,1]), mark)
        else:
            frame(b"D", bytes([2,128,2,224,1,6]), mark)
        wide = not wide

    def move(mark):
        if not wide:
            raise ValueError("pointer")
        frame(b"P", bytes([64,0,96,0]), mark)

    def start(mark, update=False):
        sheet = "^" if update else "?"
        tap(160 if update else 100, 450 if update else 297, sheet)
        if mark.islower():
            tap(220, 222, sheet)
        if update:
            capture("review")
        tap(225, 334, mark)
        opens[len(pages)-1] = (mark, 3)

    def files(second, label):
        tap(120, 82, "N")
        if not second:
            tap(28, 23, "N")
        capture(label+"files")
        tap(277, 205 if second else 162, "N")
        capture(label+"note")
        tap(288, 444, ".")

    if episode == 1:
        start("C")
        text("Café ".encode(), "C")
        text(token, "C")
        capture("draft")
        tap(160, 336, "C")
        start("K", True)
        capture("upgraded")
        tap(160, 336, "K")
        capture("saved")
        switch("K")
        move("K")
        key(1, "[")
        capture("wide")
        tap(320, 346, "]")
        key(2, "K")
        capture("cancelled")
        key(1, "[")
        switch("[")
        capture("picker")
        tap(160, 346, "]")
        # Both a delayed selection and an actual second tap are harmless.
        tap(160, 346, "]", stale=True)
        tap(160, 346, "]")
        capture("decision")
        switch("]")
        frame(b"Z", bytes([125]), "]")
        key(1, "]")  # Reflow clears any prior keyboard selection.
        key(3, "]")
        key(3, "]")
        capture("focused")
        key(1, "+")
        switch("+")
        capture("receipt")
        tap(159, 400, "K")
        tap(48, 448, ".")
        files(False, "first")
    else:
        files(False, "reopen")
        start("k")
        capture("original")
        switch("k")
        move("k")
        text(b" + ", "k")
        text(token, "k")
        key(3, "k")
        key(1, "k")
        capture("changed")
        key(1, "[")
        tap(320, 346, "]")
        capture("copy")
        tap(411, 400, "+")
        switch("+")
        capture("again")
        tap(159, 400, "k")
        tap(48, 448, ".")
        files(True, "second")
    frame(b"S", b"", ".")
    return events, names, "".join(pages), opens


def send_fixture():
    lines = []
    for n, token in enumerate([b"feedc0de", b"decafbad"], 1):
        events, names, pages, _ = send_frames(token, n)
        lines.append(pages)
        lines.extend(event.hex()+" "+names.get(i,"-") for i,event in enumerate(events))
    return "\n".join(lines)+"\n"
