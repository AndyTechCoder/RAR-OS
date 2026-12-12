"""Closed location consent exercises for two isolated boots.

The launcher supplies a synthetic accuracy challenge for the first boot.
The second has no fix. Neither the guest nor any reply selects an input.
"""


def look_frames(token, episode):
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

    def start(mark, review=False):
        tap(273, 217, "?")
        if mark == "a":
            tap(220, 247, "?")
        if review:
            capture("review")
        tap(225, 309, mark)
        opens[len(pages)-1] = (mark, 1)

    tap(254, 153, ".")
    capture("collection")
    if episode == 1:
        start("A", True)
        capture("ready")
        tap(160, 316, "@")
        capture("decision")
        tap(230, 395, "@")  # Disabled until a choice is made.
        tap(92, 390, "A")
        capture("decline")
        tap(160, 316, "@")
        tap(274, 75, "A")
        capture("cancel")
        tap(160, 316, "@")
        tap(110, 214, "@")
        # Neither an old confirmation nor a repeat on the selected row
        # is a new action on the separate Allow once button.
        tap(224, 394, "A", stale=True)
        tap(110, 214, "@")
        tap(224, 394, "A")
        capture("area")
        tap(160, 316, "@")
        tap(120, 302, "@")
        capture("pending")
        switch("@")
        tap(362, 306, "@")
        capture("docked")
        frame(b"Z", bytes([125]), "@")
        key(1, "@")
        key(3, "@")
        key(3, "@")
        key(1, "@")
        key(1, "@")
        key(3, "@")
        key(3, "@")
        capture("focused")
        key(1, "A")
        move("A")
        capture("fixed")
        switch("A")
        tap(48, 448, ".")
        start("a")
        tap(160, 164, "@")
        tap(110, 214, "@")
        tap(224, 394, "a")
        tap(160, 164, "@")
        tap(110, 302, "@")
        tap(224, 394, "a")
        capture("original")
        tap(48, 448, ".")
    else:
        start("a")
        capture("direct")
        tap(160, 164, "@")
        tap(120, 302, "@")
        capture("precise")
        tap(224, 394, "a")
        capture("unavailable")
        switch("a")
        move("a")
        capture("wide")
        key(1, "@")
        key(2, "a")
        switch("a")
        tap(48, 448, ".")
        start("A")
        capture("adapted")
        tap(160, 316, "@")
        tap(110, 214, "@")
        capture("selected")
        tap(224, 394, "A")
        capture("absent")
        tap(48, 448, ".")
    frame(b"S", b"", ".")
    return events, names, "".join(pages), opens


def look_fixture():
    lines = []
    for n, token in enumerate([b"feedc0de", b"decafbad"], 1):
        events, names, pages, _ = look_frames(token, n)
        lines.append(pages)
        lines.extend(event.hex()+" "+names.get(i,"-") for i,event in enumerate(events))
    return "\n".join(lines)+"\n"
