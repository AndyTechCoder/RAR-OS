"""Signed resource reflow, editing across the short header limit and upgrade.

Every action is fixed here. Only two eight-byte hexadecimal challenges
vary. No device identifiers, coordinates or text come from a guest.
"""


def postcard_frames(token, episode):
    if (type(episode) is not int or episode not in (1, 2) or type(token) is not bytes
            or len(token) != 8 or any(b not in b"0123456789abcdef" for b in token)):
        raise ValueError("challenge")
    events, captures, pages, opens = [], {}, ["."], {}
    wide = False

    def send(op, data, page, *, replay=0):
        stamp = replay or len(pages)
        if replay and not 0 < replay < len(pages):
            raise ValueError("replay")
        if stamp < 256:
            header = op + bytes([stamp])
        else:
            header = bytes([op[0] | 128]) + stamp.to_bytes(4, "little")
        if len(header + data) > 14 or len(events) >= 576:
            raise ValueError("step")
        events.append(header + data)
        if not replay and op != b"S":
            pages.append(page)

    def capture(label):
        if label in captures.values() or len(events) in captures:
            raise ValueError("duplicate frame")
        captures[len(events)] = label

    def point(x, y):
        if not (0 <= x < (640 if wide else 320) and 0 <= y < 480):
            raise ValueError("position")
        return x.to_bytes(2, "little") + y.to_bytes(2, "little")

    def tap(x, y, page, **parameters):
        send(b"B" if wide else b"T", point(x, y), page, **parameters)

    def enter(data, page, **parameters):
        if not 1 <= len(data) <= 8:
            raise ValueError("text")
        send(b"K" if wide else b"I", bytes([len(data)]) + data, page, **parameters)

    def key(code, page):
        if not wide:
            raise ValueError("keyboard")
        send(b"C", bytes([code]), page)

    def switch(page):
        nonlocal wide
        if wide:
            send(b"U", bytes([2, 1]), page)
        else:
            send(b"D", bytes([2, 128, 2, 224, 1, 6]), page)
        wide = not wide

    def open_app(mark, *, update=False, deny=False):
        if wide:
            raise ValueError("review")
        label = "^" if update else "?"
        tap(160, 450 if update else 425, label)
        if mark.islower():
            tap(220, 221, label)
        if deny:
            tap(241, 270, label)
        if update:
            capture("review")
        tap(232, 335, mark)
        opens[len(pages)-1] = (mark, 1 if deny else 3)

    tap(254, 153, ".")
    if episode == 1:
        open_app("M")
        enter(b"Old ", "M")
        enter(b"harbour ", "M")
        enter(token, "M")
        capture("portrait")
        switch("M")
        for phase, x in enumerate((305, 412, 560)):
            send(b"G", bytes([2, 0, phase]) + point(x, 187), "M")
        capture("selection")
        key(29, "M")                 # copy inside this invocation
        key(11, "M")
        tap(434, 247, "M")
        enter(b"cancel", "M")
        key(2, "M")
        capture("canceled")
        tap(437, 244, "M")
        enter(" café".encode(), "M")
        key(19, "-")
        key(1, "M")
        capture("resumed")
        tap(426, 277, "M")
        tap(446, 303, "M")
        switch("M")
        capture("saved")
        tap(40, 446, ".")
        open_app("m")
        switch("m")
        key(30, "m")                 # must not paste across invocations
        capture("direct")
        key(27, "m")
        for _ in range(32):
            enter(b"harbour ", "m")
        key(14, "m")
        while len(pages) < 256:
            key(11, "m")
        capture("short")
        key(11, "m")
        enter(b"stale", "m", replay=1)
        enter(token, "m")            # full 14-byte packet
        capture("extended")
        key(15, "m")
        while len(pages) < 512:
            key(21, "m")
        capture("range")
        key(27, "m")
        tap(321, 281, "m", replay=257)
        enter(b"old", "m", replay=1)
        enter("Café ".encode(), "m")
        enter(token, "m")
        tap(305, 279, "m")
        switch("m")
        capture("replaced")
        open_app("Q", update=True)
        tap(157, 178, "Q")
        capture("indicator")
        switch("Q")
        enter(b" at dawn", "Q")
        tap(335, 260, "Q")
        tap(328, 279, "Q")
        capture("committed")
        switch("Q")
        tap(46, 447, ".")
    else:
        open_app("Q")
        capture("restored")
        tap(159, 180, "Q")
        enter(b"cancel", "Q")
        tap(24, 27, "Q")
        capture("prior")
        tap(40, 447, ".")
        open_app("l", deny=True)
        enter(token, "l")
        tap(154, 237, "l")
        capture("denied")
        tap(45, 447, "!")
        capture("discard")
        tap(84, 316, "l")
        switch("l")
        key(2, "!")
        switch("!")
        tap(231, 315, ".")
        open_app("l")
        capture("intact")
        tap(156, 178, "l")
        switch("l")
        enter(b" / ", "l")
        enter(token, "l")
        capture("landscape")
        tap(326, 258, "l")
        tap(331, 280, "l")
        switch("l")
        tap(41, 446, ".")
        open_app("Q")
        capture("final")
        tap(40, 445, ".")
    send(b"S", b"", ".")
    return events, captures, "".join(pages), opens


def postcard_fixture():
    result = []
    for n, token in enumerate((b"feedc0de", b"decafbad"), 1):
        events, labels, pages, _ = postcard_frames(token, n)
        result.append(pages)
        for i, event in enumerate(events):
            result.append(event.hex() + " " + labels.get(i, "-"))
    return "\n".join(result) + "\n"
