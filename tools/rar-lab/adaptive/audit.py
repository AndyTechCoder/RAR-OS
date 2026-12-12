"""Offline validation of a retained adaptive run against *supplied* Git pins.

No Docker, emulator, compilation, checkout or execution of source under test.
Run from a reviewed tools checkout. Pin the controller independently of the
record. The only imported fixture is the local, digest-matched gesture oracle.
"""
from hashlib import sha256
import io
import json
import os
import stat
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tarfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
LAB = "tools/rar-lab/adaptive/"
MIB = 1024 * 1024
ROUTES = ("routes_arm64", "routes_x64")
CARDS = ("cards_arm64", "cards_x64")
PACK = ("pack_arm64", "pack_x64")
LOOK = ("look_arm64", "look_x64")
SENDS = ("send_arm64", "send_x64")
DEVICES = ("keys_arm64", "keys_x64", "type_arm64", "type_x64")
APPS = ("apps_arm64", "apps_x64", *DEVICES, *ROUTES, *CARDS, *SENDS, *LOOK, *PACK)
FORWARD = ("forward","refuse","withdraw")
PAIRS = (*FORWARD, "pair", "offline", "decline", "unpaired", "silent", "lostreceipt", "localtimeout", "offertimeout")
FIRST_REVIEW = "b0875443ff91acb2f63eb7a5b016ff72189c9119"
FIRST_RENDERER = "e30ef37923f07b77a07c2f9b6aeef41963c5c1641060f1874f5cdf03f743dc81"
LEGACY_PAIR = "ac9976855ed8bc80baa035647b091af668b1229c"


def check(condition, message):
    if not condition:
        raise ValueError(message)


def digest(data):
    return sha256(data).hexdigest()


def hex_value(value, width):
    return isinstance(value, str) and re.fullmatch("[a-f0-9]{%d}" % width, value)


def git(*args, data=None):
    return subprocess.run(["/usr/bin/git", "--no-replace-objects", *args], cwd=ROOT,
                          input=data, stdout=subprocess.PIPE, check=True, timeout=30).stdout


def commit(rev):
    check(hex_value(rev, 40), "literal commit required")
    check(git("cat-file", "-t", rev) == b"commit\n", "wrong Git object")
    git("merge-base", "--is-ancestor", rev, "origin/codex/rar-os-development")


def sources_digest(source):
    """Reconstruct the canonical tar from regular source blobs, in Git order."""
    commit(source)
    names = ("apps", "core", "nucleus", "sdk", "services", "tests")
    entries = git("ls-tree", "-rlz", source, "--", *names).rstrip(b"\0").split(b"\0")
    check(0 < len(entries) <= 4096, "source count")
    items, total = [], 0
    for row in entries:
        metadata, name = row.decode("ascii").split("\t", 1)
        mode, kind, oid, length = metadata.split()
        valid = (kind == "blob" and mode in ("100644", "100755") and hex_value(oid, 40)
                 and name.split("/")[0] in names and re.fullmatch(r"[a-zA-Z0-9_./+-]+", name)
                 and not {"", ".", ".."}.intersection(name.split("/")))
        check(valid and 0 <= int(length) <= 2*MIB, "source metadata")
        items.append((oid, name, int(length)))
        total += int(length)
    check(total <= 16*MIB, "source cap")
    batch = "".join(oid + "\n" for oid, _, _ in items).encode()
    blobs = io.BytesIO(git("cat-file", "--batch", data=batch))
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w") as archive:
        for oid, name, size in items:
            check(blobs.readline() == f"{oid} blob {size}\n".encode(), "blob identity")
            raw = blobs.read(size)
            check(len(raw) == size and blobs.read(1) == b"\n", "blob framing")
            item = tarfile.TarInfo(name)
            item.size = size
            archive.addfile(item, io.BytesIO(raw))
    check(not blobs.read(1) and buf.tell() <= 16*MIB, "source archive")
    return digest(buf.getvalue())


def unique(pairs):
    obj = dict(pairs)
    check(len(obj) == len(pairs), "duplicate JSON field")
    return obj


def read(path, limit):
    def opener(name, flags):
        return os.open(name, flags | os.O_NOFOLLOW | os.O_NONBLOCK)
    try:
        with open(path, "rb", opener=opener) as source:
            info = os.fstat(source.fileno())
            check(stat.S_ISREG(info.st_mode) and info.st_size <= limit,
                  "invalid or oversized file " + path.name)
            data = source.read(limit + 1)
            check(len(data) == info.st_size, "file changed size")
            return data
    except OSError as error:
        raise ValueError("invalid or missing file " + path.name) from error


def limits(values):
    check(values == {
        "Memory": 2**31, "MemorySwap": 2**31, "NanoCpus": 2_000_000_000, "PidsLimit": 128,
        "Ulimits": [{"Name": k, "Hard": v, "Soft": v}
                    for k, v in (("cpu", 90), ("fsize", 32*MIB), ("nproc", 128))],
        "Tmpfs": {"/tmp": "rw,nosuid,nodev,size=256m,uid=65532,gid=65532,mode=700"},
    }, "lab resource policy")


def profile(r, pin, rev):
    check(r["controller"] == pin and r["source"] == rev and r["passed"] is True,
          "run pin or status")
    arch, scenario = r["arch"], r["scenario"]
    check(arch in ("arm64", "x86_64") and
          scenario in ("boot", "workspace", "session", "persistence", "recovery", "removal", "clients", "seat", *APPS, *PAIRS), "scenario")
    pair = scenario in PAIRS
    challenges = [r["nonce"], r["second"]]
    volumes = [r["volume"]]
    if pair:
        check((pin == LEGACY_PAIR and scenario == "pair" and "paired_review" not in r) or
              (pin != LEGACY_PAIR and type(r.get("paired_review")) is int and r["paired_review"] == 1),
              "unknown review contract")
        check(arch != r["peer"] and r["peer"] in ("arm64", "x86_64"), "peer identity")
        challenges.append(r["third"])
        volumes.append(r["other_volume"])
        if scenario in FORWARD:
            challenges.append(r["writer"])
            sizes=r["packed"]
            check(type(sizes) is list and len(sizes)==3 and
                  all(type(n) is int and 1024<=n<=16*MIB for n in sizes)
                  and sum(sizes)<=20*MIB, "bounded packed images")
    elif scenario in ("removal","clients"):
        challenges.append(r["third"])
    for cells, size in [(challenges, 8), (volumes, 32)]:
        check(all(hex_value(v, size) for v in cells) and len(set(cells)) == len(cells),
              "test fixture identities")
    other = ["peer-a","peer-b"] if pair else ["native-a","native-b"] if scenario in ("removal","clients") else []
    if scenario in FORWARD:
        other.extend(("writer-a","writer-b"))
    phases = ["build-a", "build-b", *other, "launch"]
    check([a["phase"] for a in r["records"]] == phases, "phases")
    return arch, scenario


def program(r, scripts, record, primary_length):
    """Bind ordered program arguments, images, helper input and test mode."""
    arch, mode = r["arch"], r["scenario"]
    phase = record["phase"]
    peer = phase.startswith("peer-")
    kind = "launch" if phase == "launch" else "build"
    header = (scripts["guard.py"] + "\n" + scripts[kind + ".py"] +
              "\nguard(" + repr(r["images"][kind]["tools"]) + ")\n")
    args = [arch, mode, record["input"], r["nonce"], r["second"], r["volume"]]
    if kind == "build":
        args = [r["peer"] if peer else arch, scripts["packer"]]
        if not peer:
            args.append(mode in APPS or (mode in FORWARD and phase.startswith("writer-"))
                        or mode in ("removal","clients") and not phase.startswith("native-"))
            if mode == "recovery":
                args.append(True)
            if mode == "clients":
                args.extend([False,True])
            if mode == "seat" or mode in DEVICES:
                args.extend([False,False,True])
        return header + "build(" + ",".join(map(repr, args)) + ")"
    if mode in ("removal","clients"):
        hashes = tuple(r["records"][n]["output"] for n in (0, 2))
        args = [arch, primary_length, hashes, [r["nonce"],r["second"],r["third"]], r["volume"]]
        if mode == "clients":
            args.append(True)
        return header + scripts["removal.py"] + "\nremoval(" + ", ".join(map(repr,args)) + ")"
    if mode in FORWARD:
        args=[arch,tuple(r["packed"]),tuple(r["records"][n]["output"] for n in (0,2,4)),
              [r["writer"],r["nonce"],r["second"],r["third"]],
              (r["volume"],r["other_volume"]),mode]
        return (header+scripts["sends.py"]+"\n"+scripts["pair.py"]+"\n"+scripts["forward.py"]
                +"\nforward("+", ".join(map(repr,args))+")")
    if mode in PAIRS:
        hashes = tuple(r["records"][n]["output"] for n in (0, 2))
        args = [arch, primary_length, hashes, [r["nonce"], r["second"], r["third"]],
                (r["volume"], r["other_volume"])]
        if r.get("paired_review") == 1:
            args.append(mode)
        return header + scripts["pair.py"] + "\npair(" + ", ".join(map(repr, args)) + ")"
    if mode == "seat" or mode in DEVICES:
        header += scripts["seat.py"] + "\n"
    if mode in APPS:
        header += scripts["device_apps.py" if mode in DEVICES else "packing.py" if mode in PACK else "look.py" if mode in LOOK else "sends.py" if mode in SENDS else "postcards.py" if mode in CARDS else "routes.py" if mode in ROUTES else "app_frames.py"] + "\n"
    return header + "launch(" + ",".join(map(repr, args)) + ")"


class Audit:
    def __init__(self, pin, controller_hash, source):
        commit(pin)
        def blob(name):
            return git("cat-file", "blob", pin + ":" + LAB + name)
        check(digest(blob("controller.py")) == controller_hash, "unreviewed controller")
        self.pin, self.rev, self.controller = pin, source, controller_hash
        self.images = json.loads(blob("images.json"), object_pairs_hook=unique)
        self.scripts = {name: blob(name).decode() for name in (
            "guard.py", "build.py", "launch.py", "pair.py", "app_frames.py")}
        self.scripts["packer"] = git("cat-file", "blob",
                                      pin + ":tools/rar-lab/modern/boot_image.py").decode()
        self.source_hash = sources_digest(source)
        self.verify = runpy.run_path(str(HERE / "verify.py"))["verify"]
        self.seen = set()

    def run(self, path):
        check(path.is_dir() and not path.is_symlink(), "run directory")
        journal = read(path/"run.json", 256*1024)
        r = json.loads(journal, object_pairs_hook=unique)
        arch, scenario = profile(r, self.pin, self.rev)
        check(path.name == "-".join((self.rev[:12], arch, scenario, r["nonce"])), "run name")
        check(r["images"] == self.images and r["runner"]["system"] == "Linux", "lab identity")
        audit = {"controller_sha256": self.controller, "input_tar_sha256": self.source_hash,
                 "journal_sha256": digest(journal), "phases": {}}
        if scenario == "seat":
            script = git("cat-file","blob",self.pin+":"+LAB+"seat.py")
            self.scripts["seat.py"] = script.decode()
            audit["gestures_sha256"] = digest(script)
        if scenario in DEVICES:
            script = git("cat-file","blob",self.pin+":"+LAB+"seat.py")
            self.scripts["seat.py"] = script.decode()
            audit["device_transport_sha256"] = digest(script)
            self.scripts["device_apps.py"] = git("cat-file","blob",self.pin+":"+LAB+"device_apps.py").decode()
        if scenario in PACK:
            self.scripts["packing.py"] = git("cat-file","blob",self.pin+":"+LAB+"packing.py").decode()
        if scenario in LOOK:
            self.scripts["look.py"] = git("cat-file","blob",self.pin+":"+LAB+"look.py").decode()
        if scenario in FORWARD:
            self.scripts["forward.py"]=git("cat-file","blob",self.pin+":"+LAB+"forward.py").decode()
        if scenario in SENDS or scenario in FORWARD:
            self.scripts["sends.py"] = git("cat-file","blob",self.pin+":"+LAB+"sends.py").decode()
        if scenario in CARDS:
            self.scripts["postcards.py"] = git("cat-file","blob",self.pin+":"+LAB+"postcards.py").decode()
        if scenario in ROUTES:
            self.scripts["routes.py"] = git("cat-file","blob",self.pin+":"+LAB+"routes.py").decode()
        if scenario in ("removal","clients"):
            script = git("cat-file","blob",self.pin+":"+LAB+"removal.py")
            self.scripts["removal.py"] = script.decode()
            audit["gestures_sha256"] = digest(script)
        primary = 0
        for rec in r["records"]:
            phase = rec["phase"]
            check(hex_value(rec["id"], 64) and rec["id"] not in self.seen, "container identity")
            self.seen.add(rec["id"])
            limits(rec["limits"])
            check(0 < rec["elapsed"] <= 134 and rec["client"] == rec["exit"] == 0
                  and rec["oom"] is False, "completion")
            log = read(path/(phase+".log"), 256*1024)
            out = read(path/(phase+".out"), 20*MIB)
            check(rec["output"] == digest(out) and hex_value(rec["input"], 64), "phase bytes")
            if phase == "build-a":
                primary = len(out)
            if phase != "launch":
                check(rec["input"] == self.source_hash and 1024 <= len(out) <= 16*MIB, "build input")
            else:
                json.loads(out, object_pairs_hook=unique)
            expected = program(r, self.scripts, rec, primary)
            check(rec["program"] == digest(expected.encode()), "controller arguments")
            audit["phases"][phase] = {"program_sha256": rec["program"], "log_sha256": digest(log),
                                      "elapsed_seconds": rec["elapsed"]}
        fixture = None
        if scenario in APPS or scenario in FORWARD:
            name = "device_apps.py" if scenario in DEVICES else "packing.py" if scenario in PACK else "look.py" if scenario in LOOK else "sends.py" if scenario in SENDS or scenario in FORWARD else "postcards.py" if scenario in CARDS else "routes.py" if scenario in ROUTES else "app_frames.py"
            fixture = self.scripts[name].encode()
            # The previous gesture stream is reviewed and separately pinned.
            # Never execute arbitrary code from a source under evaluation.
            if self.pin == "c7163dec6999477d8952b2bd3560992e2f1d7f2e":
                check(digest(fixture) == "d534a3dfee7d72bed73b1469724eb2d30044ac9c97dea49284e79f9dc3b2f881",
                      "historic gesture fixture drift")
            elif self.pin == "b0e72a1c6cc6bac8bb37d79f9f68c365c5f80a74":
                check(digest(fixture) == "fbb05ae948ecc8046b54c27c27dde66f37f8161fe2e4d6a871dfd0fe1883fe84",
                      "prior touch fixture drift")
            else:
                check(fixture == read(HERE/name, 128*1024), "gesture fixture drift")
            audit["gestures_sha256"] = digest(fixture)
        # Read each replay once, then hash and compare exactly those bytes.
        # The strict verifier cannot reopen a replaced path between steps.
        native_reference = None
        reviewed_pair = scenario in PAIRS and self.pin != LEGACY_PAIR
        if reviewed_pair:
            renderer = "1d0cd946010db1e304e1856aaac954d44911ec89" if self.pin==FIRST_REVIEW else self.pin
            oracle = "forward.rs" if scenario in FORWARD else "nearby.rs"
            audit["readback_renderer_sha256"] = digest(git("cat-file","blob",renderer+":"+LAB+oracle))
            if self.pin==FIRST_REVIEW:
                check(audit["readback_renderer_sha256"]==FIRST_RENDERER,"initial renderer drift")
        if reviewed_pair or scenario in (*APPS, "removal", "clients", "session", "seat"):
            native_reference = read(path/"reference.txt", 1024 if scenario == "session" else 4096)
        elif scenario in ("workspace","recovery"):
            native_reference = read(path/"reference.ppm", 2*MIB)
        if native_reference is not None:
            audit["reference_sha256"] = digest(native_reference)
        result = self.verify(path, fixture, native_reference)
        check(result["source"] == self.rev and result["controller"] == self.pin and
              "build_images" in result, "missing pin or image information")
        check(scenario not in PAIRS or "peer_images" in result, "missing peer image measurements")
        if reviewed_pair:
            offset = int(scenario in FORWARD)
            if offset:
                check("writer_images" in result and result["episodes"][0]["applications"]["compared"] is True,
                      "missing offline writer proof")
            check(all(e["connection"]["compared"] is True for e in result["episodes"][offset:offset+2]),
                  "missing paired frame comparison")
            check(audit["readback_renderer_sha256"] == result["renderer_sha256"],
                  "expected presenter changed")
        check(scenario not in ("removal","clients") or "native_images" in result, "missing native measurements")
        check(digest(read(path/"run.json", 256*1024)) == audit["journal_sha256"], "journal changed")
        if scenario == "session":
            check(result["episodes"][0]["application"].get("compared") is True,
                  "native session missing reference comparison")
        result["verified_inputs"] = audit
        return result


if __name__ == "__main__":
    check(5 <= len(sys.argv) <= 36, "expected controller, controller SHA-256, source and run directories")
    task = Audit(*sys.argv[1:4])
    print(json.dumps([task.run(Path(name)) for name in sys.argv[4:]], indent=2))
