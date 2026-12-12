"""Closed synthetic user gestures shared with the host replay and verifier.
No command, path, additional device or input comes from an application.
"""


def app_frames(token, episode):
    if (not isinstance(token, bytes) or len(token) != 8 or
            any(c not in b"0123456789abcdef" for c in token) or episode not in (1, 2)):
        raise ValueError("challenge")
    events = []
    pages = ["."]
    snapshots = {}
    opens = {}
    wide = False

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
        if not 1 <= len(text) <= 8:
            raise ValueError("text length")
        send(b"K" if wide else b"I", bytes([len(text)]) + text, page)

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
        type_text(token, "N")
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
        type_text(b"Caf\xc3\xa9 ", "C")
        type_text(token, "C")
        touch(160, 336, "C")
        touch(28, 26, "C")
        capture("card")
        close()

        select(3)
        confirm(1, "J", 3)
        type_text(b"Sunrise ", "J")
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
        close()
        select(3)
        direct(1)
        confirm(1, "j", 3)
        capture("entries")
        type_text(token, "j")
        send(b"C", b"\x01", "j")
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
    send(b"S", b"", ".")
    return events, snapshots, "".join(pages), opens


def frame_fixture():
    result = []
    for episode, token in enumerate((b"feedc0de", b"decafbad"), 1):
        frames, captures, pages, _ = app_frames(token, episode)
        result.append(pages)
        for i, packet in enumerate(frames):
            result.append(packet.hex() + " " + captures.get(i, "-"))
    return "\n".join(result) + "\n"
