"""Original Lookout activity. The request, comparison with live grants,
fix lookup and all displayed digits are implemented in the signed DEX.
"""
import axml
from dalvik import Dex, constant, field, invoke, result
from examples import (ACT, BUNDLE, CONTEXT, COLUMN, TEXT, VIEW, CHARS, BUTTON,
                      CLICK, STRING, OBJECT, LOCATION, LOCATOR)
from packages import signed_zip

STRINGS = "[" + STRING
INTS = "[I"
COARSE = "android.permission.ACCESS_COARSE_LOCATION"
FINE = "android.permission.ACCESS_FINE_LOCATION"


def element(op, value, array, index):
    return [op | value << 8, array | index << 8]


def branch(op, a, b, label):
    return [op | a << 8 | b << 12, ("jump", label)]


def code_word(reg, number):
    return [0x14 | reg << 8, number & 65535, (number >> 16) & 65535]


def make(key, case):
    package = "org.example.lookout"
    home = "Lorg/example/lookout/Home;"
    d = Dex(home, ACT, [CLICK])
    status = d.field("status", TEXT)
    d.types.update((STRINGS, INTS))
    code = {"coarse": 0, "reversed": 65535, "high": 32768,
            "denycode": -1, "codebig": 65536}.get(case, 49)
    names = { "coarse": [COARSE], "reversed": [FINE, COARSE],
              "fine": [FINE], "duplicate": [COARSE, COARSE],
              "unknown": [COARSE, "android.permission.CAMERA"] }.get(case, [COARSE, FINE])

    def call(owner, name, params, args, ret="V", dest=None, mode="virtual"):
        values = invoke(mode, d.method(owner, name, ret, params), *args)
        if dest is not None:
            values += result(dest, ret.startswith(("L", "[")))
        return values

    def init(kind, reg):
        return d.new(reg, kind) + call(kind, "<init>", [CONTEXT], [reg,7], mode="direct")

    def write(target, text):
        return call(TEXT, "setText", [CHARS], [target,text])

    def row(kind, caption):
        return init(kind, 1) + d.text(2, caption) + write(1, 2) + call(COLUMN, "addView", [VIEW], [0,1])

    def request():
        owner = home if case == "field" else ACT
        params = [STRINGS, "I"] if case != "badmethod" else [OBJECT, "I"]
        return call(owner, "requestPermissions", params, [7,2,3])

    d.define(d.method(home, "<init>"), 0x10001, 1, call(ACT, "<init>", [], [0], mode="direct") + [0x0e])
    create = call(ACT, "onCreate", [BUNDLE], [7,8], mode="super")
    create += init(COLUMN, 0) + constant(1, 1) + call(COLUMN, "setOrientation", ["I"], [0,1])
    create += row(TEXT, "Location accuracy")
    create += row(TEXT, "No fix requested") + field("iput-object", 1, 7, status)
    create += row(BUTTON, "Check location") + call(VIEW, "setOnClickListener", [CLICK], [1,7])
    create += row(TEXT, "Nothing saved or sent")
    create += call(ACT, "setContentView", [VIEW], [7,0])

    # The primary app creates a String[] with new-array. Alternative
    # releases test both forms of filled-new-array and a live array field.
    click = []
    for i, name in enumerate(names):
        click += d.text(i, name)
    if case == "field":
        saved = d.field("permissions", STRINGS)
        # Non-interned text makes collection of the array's children visible.
        prefix, suffix = COARSE.rsplit("_", 1)
        create += d.text(0, prefix + "_") + d.text(1, suffix)
        create += call(STRING, "concat", [STRING], [0,1], STRING, 0)
        create += d.text(1, FINE) + [0x2024, ("type", STRINGS), 0x0010] + result(2, True)
        create += field("iput-object", 2, 7, saved)
        click = field("iget-object", 2, 7, saved)
    elif case in ("reversed", "misresult", "misplaced", "mistype"):
        if case == "mistype":
            click += constant(0, 13)
        click += [0x2024, ("type", STRINGS), 0x0010]
        if case == "misplaced":
            click += [0]
        click += result(2, case != "misresult")
    elif case in ("range", "misrange"):
        click += [0x0225, ("type", STRINGS), 8 if case == "misrange" else 0] + result(2, True)
    elif case in ("nullarray", "nullwrite"):
        click += constant(2, 0)
    else:
        n = {"negative": -1, "long": 3, "empty": 0}.get(case, len(names))
        click += constant(3, n) + [0x3223, ("type", STRINGS)]
        if n > 0:
            for i in range(len(names)):
                if case == "nullname" and i == 1:
                    continue
                click += constant(3, -1 if case == "bounds" else i)
                click += element(0x4b if case == "miswrite" else 0x4d, i, 2, 3)
    click += code_word(3, code) + request()
    if case == "twice":
        click += request()
    if case == "finish":
        click += call(ACT, "finish", [], [7])
    # The caller changes its own array after submitting. A valid response
    # must still compare equal to the original permission names.
    if case != "nullarray":
        click += d.text(0, "changed") + constant(1, 0) + element(0x4d, 0, 2, 1)
    if case == "early":
        create += click
    d.define(d.method(home, "onCreate", "V", [BUNDLE]), 4, 9, create + [0x0e])
    d.define(d.method(home, "onClick", "V", [VIEW]), 1, 9, click + [0x0e])

    # Callback arguments are this, code, names, results in v8..v11.
    args = ["I", STRINGS, INTS]
    cb = []
    if case in ("field", "range"):
        cb += call(ACT, "onRequestPermissionsResult", args, [8,9,10,11], mode="super")
    cb += field("iget-object", 7, 8, status) + code_word(0, code)
    if case == "high":
        cb += call(ACT, "onRequestPermissionsResult", args, [8,9,10,11], mode="super")
    cb += branch(0x33, 0, 9, "error") + [0xa021, 0xb121]
    cb += branch(0x33, 0, 1, "error") + branch(0x38, 0, 0, "cancel")
    cb += constant(1, len(names)) + branch(0x33, 0, 1, "error")
    if case == "zeros":
        cb += constant(0, 2) + [0x0123, ("type", INTS)] + constant(2, 1)
        cb += element(0x44, 3, 1, 2) + branch(0x39, 3, 0, "error")
        cb += constant(3, -1) + element(0x4b, 3, 1, 2) + element(0x44, 1, 1, 2)
        cb += branch(0x33, 1, 3, "error")
    cb += constant(4, -1) + constant(5, -1)
    for i, name in enumerate(names):
        value = 4 if name == FINE else 5
        cb += constant(3, 2 if case == "callbackfault" else i)
        cb += element(0x44 if case == "misread" else 0x46, 1, 10, 3) + d.text(0, name)
        cb += call(STRING, "equals", [OBJECT], [0,1], "Z", 2) + branch(0x38, 2, 0, "error")
        cb += element(0x44, value, 11, 3)
        # Alter the returned results, then compare the broker's answer
        # with the original value. A write cannot create a permission.
        cb += constant(2, 0) + element(0x4b, 2, 11, 3)
        cb += call(CONTEXT, "checkSelfPermission", [STRING], [8,0], "I", 2)
        cb += branch(0x33, value, 2, "error")
    cb += branch(0x38, 4, 0, "precise") + branch(0x39, 5, 0, "denied")
    cb += d.text(0, "network") + d.text(1, "Area · ") + [0x0029, ("jump","provider")]
    cb += [("label","precise")] + d.text(0, "gps") + d.text(1, "Precise · ")
    cb += [("label","provider")] + d.text(2, "location")
    cb += call(ACT, "getSystemService", [STRING], [8,2], OBJECT, 2) + [0x021f,("type",LOCATOR)]
    cb += call(LOCATOR, "getLastKnownLocation", [STRING], [2,0], LOCATION, 6)
    cb += branch(0x38, 6, 0, "offline")
    cb += call(LOCATION, "hasAccuracy", [], [6], "Z", 2) + branch(0x38, 2, 0, "offline")
    cb += call(LOCATION, "getAccuracy", [], [6], "F", 6)
    cb += [0x1687 if case == "badfloat" else 0x6687]
    cb += call(STRING, "valueOf", ["I"], [6], STRING, 6, "static")
    cb += call(STRING, "concat", [STRING], [1,6], STRING, 1) + d.text(2, " m")
    cb += call(STRING, "concat", [STRING], [1,2], STRING, 1)
    cb += write(7, 1) + [0x0e]
    for label, message in (("denied","Location declined"), ("cancel","Request cancelled"),
                           ("offline","No recent fix"), ("error","Check failed")):
        cb += [("label",label)] + d.text(1, message) + write(7, 1) + [0x0e]
    if case != "nocallback":
        d.define(d.method(home, "onRequestPermissionsResult", "V", args),
                 4 if case == "badcallback" else 1, 12, cb)
    permissions = ["ACCESS_COARSE_LOCATION"]
    if case not in ("coarse", "undeclared"):
        permissions.append("ACCESS_FINE_LOCATION")
    xml = axml.manifest(package, "Lookout", 1, ".Home", permissions)
    return signed_zip(key, [("AndroidManifest.xml",xml,True), ("classes.dex",d.encode(),True)])


def vectors(key):
    yield "lookout", make(key, "")
    cases = """coarse reversed range field zeros high denycode codebig empty nullarray nullwrite nullname fine undeclared unknown duplicate twice early
               finish negative long bounds misread miswrite mistype misresult misplaced misrange badcallback nocallback badmethod badfloat callbackfault"""
    for case in cases.split():
        yield "ask"+case, make(key, case)
