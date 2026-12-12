"""Two boots, two signed programs and deliberately different launch routes.

Only the lab's eight hexadecimal digits can vary. Physical coordinates,
IDs, keys and captures are fixed here, independent of guest layout code.
"""


def route_frames(token, episode):
    if (not isinstance(token, bytes) or len(token) != 8 or episode not in (1, 2)
            or any(v not in b"0123456789abcdef" for v in token)):
        raise ValueError("challenge")
    events = []
    pages = ["."]
    snapshots = {}
    opens = {}
    wide = False

    def send(prefix, data, page, *, stale=False):
        n = len(pages)
        payload = prefix + bytes([n - int(stale)]) + data
        if not 2 <= len(payload) <= 11 or n >= 128:
            raise ValueError("step")
        events.append(payload)
        if not stale and prefix != b"S":
            pages.append(page)

    def tap(x, y, page, *, stale=False):
        if not (0 <= x < (640 if wide else 320) and 0 <= y < 480):
            raise ValueError("position")
        send(b"B" if wide else b"T", x.to_bytes(2, "little") + y.to_bytes(2, "little"),
             page, stale=stale)

    def key(code, page):
        if not wide:
            raise ValueError("physical key")
        send(b"C", bytes([code]), page)

    def enter(data, page):
        if not 1 <= len(data) <= 8:
            raise ValueError("text")
        send(b"K" if wide else b"I", bytes([len(data)]) + data, page)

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

    def review(page, *, update=False, deny=False):
        way = page in "WwYyZv"
        sheet = "^" if update else "?"
        if update:
            tap(321 if wide else 171, 449, sheet)
        elif wide:
            tap(524 if way else 367, 385, sheet)
        else:
            tap(235 if way else 82, 428, sheet)
        if page.islower():
            tap(402 if wide else 227, 222 if way else 247, sheet)
        if deny:
            tap(435 if wide else 245, 272, sheet)
        if update and way:
            capture("progressreview" if page == "Z" else "newversion")
        tap(413 if wide else 226, 334 if way else 309, page)
        opens[len(pages)-1] = (page, 3 if way and not deny else 1)

    def close():
        tap(212 if wide else 48, 447, ".")

    def long_line(page):
        for block in (b"harbour ", b"at dawn ", b"by ferry", b" route: ", token):
            enter(block, page)
        key(1, page)

    tap(254, 153, ".")
    if episode == 1:
        capture("grid")
        review("S")
        tap(122, 371, "S")
        tap(112, 346, "S")               # r on the RAR keyboard
        capture("draft")
        switch("S")
        enter(token, "S")
        key(18, "S")                      # EOF with a draft must be ignored
        key(1, "S")
        capture("checksum")
        close()
        review("s")
        enter(b"r", "s")
        enter(token, "s")
        key(1, "s")
        switch("s")
        capture("same")
        close()
        review("W")
        enter(b"Bay ", "W")
        enter(token, "W")
        tap(161, 450, "W")               # no upgrade while dirty
        capture("home")
        tap(157, 287, "W")
        tap(116, 245, "W")
        tap(272, 346, "W")               # o into the private child
        tap(27, 26, "W")                 # dismiss keyboard
        capture("detail")
        tap(27, 26, "W")                 # cancel
        tap(27, 26, "W", stale=True)     # do not close the restored Home
        capture("cancel")
        tap(157, 287, "W")
        switch("W")
        key(19, "-")
        key(1, "W")
        enter(b" A", "W")
        key(8, "W")                      # upgrade blocked by active child
        tap(427, 276, "W")
        capture("returned")
        key(8, "W")                      # result is not a durable checkpoint
        tap(451, 302, "W")
        switch("W")
        review("y", update=True)
        tap(153, 181, "y")
        switch("y")
        enter(b"2", "y")
        tap(322, 225, "y")
        tap(320, 282, "y")
        switch("y")
        capture("signed")
        close()
        review("S")
        review("H", update=True)
        switch("H")
        long_line("H")
        switch("H")
        capture("revised")
        close()
    else:
        review("Y")
        capture("reopen")
        review("Z", update=True)
        tap(158, 181, "Z")
        capture("progress")
        switch("Z")
        enter(b"cancel", "Z")
        key(2, "Z")
        tap(257, 221, "Z")
        enter(b" B", "Z")
        tap(252, 260, "Z")
        capture("original")
        tap(242, 280, "Z")
        close()
        review("v", deny=True)
        enter(token, "v")
        tap(255, 280, "v")
        switch("v")
        capture("denied")
        tap(48, 447, "!")
        capture("unsaved")
        tap(83, 316, "v")                 # back leaves the draft intact
        tap(292, 26, "!")
        tap(232, 316, ".")                # explicit discard
        review("v")
        capture("intact")
        tap(143, 180, "v")
        tap(27, 26, "v")
        close()
        review("H")
        switch("H")
        long_line("H")
        capture("second")
        close()
        review("h")
        long_line("h")
        switch("h")
        capture("literal")
        close()
    send(b"S", b"", ".")
    return events, snapshots, "".join(pages), opens


def route_fixture():
    result = []
    for n, token in enumerate((b"feedc0de", b"decafbad"), 1):
        events, names, pages, _ = route_frames(token, n)
        result.append(pages)
        for i, event in enumerate(events):
            result.append(event.hex() + " " + names.get(i, "-"))
    return "\n".join(result) + "\n"
