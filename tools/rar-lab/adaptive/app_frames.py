"""Closed synthetic user gestures shared with the host replay and verifier.
No command, path, additional device or input comes from an application.
"""


def app_frames(token, episode, *, placeholders=None):
    if (not isinstance(token, bytes) or len(token) != 8 or
            any(c not in b"0123456789abcdef" for c in token) or episode not in (1, 2)):
        raise ValueError("challenge")
    events = []
    pages = ["."]
    snapshots = {}
    opens = {}
    wide = False
    scale = 100

    def send(prefix, data, page, *, stale=False):
        n = len(pages)
        payload = prefix + bytes([n - int(stale)]) + data
        if not 2 <= len(payload) <= 11 or n >= 245:
            raise ValueError("app step")
        events.append(payload)
        if not stale and prefix != b"S":
            pages.append(page)

    def touch(x, y, page, *, stale=False):
        if not (0 <= x < (640 if wide else 320) and 0 <= y < 480):
            raise ValueError("position")
        send(b"B" if wide else b"T", x.to_bytes(2, "little") + y.to_bytes(2, "little"),
             page, stale=stale)

    def type_text(text, page):
        if not wide or not 1 <= len(text) <= 8:
            raise ValueError("physical keyboard")
        send(b"K", bytes([len(text)]) + text, page)

    def key(name, page):
        # Fixed centers in the trusted five-row layout. Keep physical
        # positions independent of the guest hit tester and font.
        if wide:
            raise ValueError("panel keyboard only")
        controls = {"shift": (3, 0, 3), "erase": (3, 17, 3),
                    "hide": (4, 0, 3), "layer": (4, 3, 3),
                    " ": (4, 8, 6), "send": (4, 16, 4),
                    "é": (0, 2, 2)}
        if name in controls:
            row, first, units = controls[name]
        else:
            for row, chars in enumerate(("1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm")):
                if len(name) == 1 and name in chars:
                    first = (0, 0, 1, 3)[row] + 2 * chars.index(name)
                    units = 2
                    break
            else:
                raise ValueError("unknown key")
        w = 32000 // scale
        h = 48000 // scale
        box = h * 4 // 10
        def middle(i, span, size, total):
            return (i * size // total + (i + span) * size // total) // 2
        x = 1 + middle(first, units, w - 2, 20)
        y = h - box + 2 + middle(row, 1, box - 4, 5)
        touch((x * scale + 99) // 100, (y * scale + 99) // 100, page)

    def challenge(page):
        for index, digit in enumerate(token):
            if placeholders is not None:
                placeholders[len(events)] = index
            key(chr(digit), page)

    def switch(page):
        nonlocal wide
        if wide:
            send(b"U", bytes([2, 1]), page)
        else:
            send(b"D", bytes([2, 128, 2, 224, 1, 6]), page)
        wide = not wide

    def capture(label):
        if label in snapshots.values() or len(events) in snapshots:
            raise ValueError("duplicate frame")
        snapshots[len(events)] = label

    def select(index):
        touch(350 if wide else 100, (116 + 56 * index) if wide else (197 + 50 * index), "?")

    def confirm(n, page, rights):
        touch(404 if wide else 225, 309 + 25 * n, page)
        opens[len(pages)-1] = (page, rights)

    def direct(n):
        touch(404 if wide else 220, 247 - n * 25, "?")

    def close():
        touch(211 if wide else 48, 448, ".")

    if episode == 1:
        capture("library")
        touch(42, 82, "N")
        touch(288, 389, "N")
        challenge("N")
        capture("typing")
        key("hide", "N")
        touch(292, 24, "N")    # explicitly save the native note
        touch(288, 444, ".")
        select(0)
        touch(251, 271, "?")   # notifications
        touch(251, 321, "?")   # approximate location
        capture("review")
        confirm(3, "T", 15)
        capture("trail")
        touch(160, 337, "T")
        capture("notice")
        touch(160, 337, "T")   # dismiss only
        touch(160, 337, "T", stale=True)
        switch("T")
        capture("docked")
        touch(449, 443, "-")
        send(b"C", b"\x01", "T")
        touch(319, 444, "^")   # signed upgrade
        touch(437, 271, "^")   # remove notification consent
        confirm(3, "U", 11)
        send(b"C", b"\x01", "U")
        switch("U")
        capture("updated")
        close()

        select(1)
        confirm(1, "R", 3)    # original progress widget
        touch(160, 225, "R")
        capture("reading")
        close()
        select(2)
        confirm(1, "C", 3)
        touch(120, 276, "C")
        for name in ("shift", "c", "a", "f", "layer", "shift"):
            key(name, "C")
        capture("accents")
        key("é", "C")
        key(" ", "C")
        challenge("C")
        capture("entry")
        key("send", "C")  # Done must not activate Save

        touch(160, 336, "C")
        touch(28, 26, "C")
        capture("card")
        close()

        select(3)
        confirm(1, "J", 3)
        touch(122, 371, "J")
        for name in ("shift", *"sunrise "):
            key(name, "J")
        capture("draft")
        switch("J")
        type_text(token, "J")
        send(b"C", b"\x01", "J")
        capture("journal")
        close()
        select(4)
        confirm(0, "G", 1)
        touch(320, 240, "G")
        capture("moon")
        close()
        select(5)
        touch(444, 297, "?")   # child process
        confirm(2, "F", 67)
        close()
        switch(".")
    else:
        touch(42, 82, "N")
        touch(288, 444, ".")
        select(0)
        direct(3)
        confirm(3, "u", 3)
        capture("prior")
        touch(155, 189, "u")
        switch("u")
        capture("direct")
        close()
        select(2)
        direct(1)
        confirm(1, "c", 3)
        capture("restored")
        switch("c")
        touch(121, 136, "c")
        key("x", "c")
        capture("literal")
        key("erase", "c")
        touch(25, 24, "c")  # Back only dismisses entry
        switch("c")
        close()
        select(3)
        direct(1)
        confirm(1, "j", 3)
        capture("entries")
        switch("j")
        scale = 125
        send(b"Z", bytes([scale]), "j")
        touch(103, 370, "j")
        challenge("j")
        capture("scaled")
        key("send", "j")
        scale = 100
        send(b"Z", bytes([scale]), "j")
        switch("j")
        send(b"C", bytes([18]), "j")
        close()
        select(3)
        touch(435, 272, "?")   # deny private storage
        confirm(1, "J", 1)
        close()
        select(5)
        direct(2)
        touch(444, 297, "?")
        confirm(2, "f", 67)
        close()
        switch(".")
        select(4)
        direct(0)
        confirm(0, "b", 1)
        capture("sun")
        touch(157, 210, "b")
        close()
        select(1)
        direct(1)
        confirm(1, "p", 3)
        touch(160, 225, "p")
        close()
    # Work has its own signed version floor, documents and grants. This
    # is the same binary as the original Personal install on both boards.
    touch(251, 30, "%")
    if episode == 1:
        capture("profiles")
    touch(84, 258, ".")        # Work
    select(0)
    if episode == 1:
        confirm(3, "T", 3)
        touch(160, 337, "T")   # one mile on version 1
        touch(160, 26, "&")
        capture("access")
        touch(82, 383, "T")    # Back retains the view
        touch(160, 26, "&")
        touch(220, 383, ".")   # End access
        touch(251, 30, "%")
        touch(84, 201, ".")    # Personal
    else:
        direct(3)
        confirm(3, "t", 3)
        capture("work")
        switch("t")
        send(b"C", b"\x14", "&")
        send(b"C", b"\x04", "&")
        send(b"C", b"\x01", ".")
        send(b"C", b"\x14", "%")
        send(b"C", b"\x03", "%")
        send(b"C", b"\x01", ".")
        switch(".")
    send(b"S", b"", ".")
    return events, snapshots, "".join(pages), opens


def frame_fixture():
    result = []
    for episode, token in enumerate((b"feedc0de", b"decafbad"), 1):
        indices = {}
        frames, captures, pages, _ = app_frames(token, episode, placeholders=indices)
        result.append(pages)
        for i, packet in enumerate(frames):
            result.append(packet.hex() + " " + captures.get(i, "-") + " " + str(indices.get(i, "-")))
    return "\n".join(result) + "\n"
