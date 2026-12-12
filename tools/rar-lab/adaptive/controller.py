"""Reviewed branch-only RAR Lab controller. See README for the invocation."""
import base64
import hashlib
import io
import json
import os
import platform
import re
import secrets
import selectors
import subprocess
import sys
import tarfile
import time
from pathlib import Path

BRANCH = "codex/rar-os-development"
PREFIX = "tools/rar-lab/adaptive/"
DOCKER = ["/usr/local/bin/docker", "--host=unix:///var/run/docker.sock"]
ROOT = Path("/workspace/RAR-OS")
WORK = Path("/workspace/work/rar-evidence")
MIB = 1024 * 1024
# One count per guest boot, fixed by the reviewed launcher. The guest
# cannot add an extra capture or choose an alternative input script.
CAPTURES = {
    "clients": (8, 11, 5),
    "seat": (11, 1),
    "keys_arm64": (11, 11), "keys_x64": (11, 11),
    "type_arm64": (11, 11), "type_x64": (11, 11),
    "boot": (0,), "workspace": (3,), "persistence": (0, 0),
    "session": (6, 0), "recovery": (1, 1),
    "localtimeout": (2, 2, 0), "offertimeout": (2, 5, 0),
    "pair": (2, 7, 0), "offline": (2, 3, 0), "decline": (2, 7, 0),
    "silent": (2, 4, 0), "unpaired": (2, 4, 0), "lostreceipt": (2, 7, 0),
    "forward": (5, 3, 7, 0), "refuse": (5, 3, 7, 0), "withdraw": (5, 2, 3, 0),
    "pack_arm64": (13, 9), "pack_x64": (13, 9),
    "look_arm64": (13, 9), "look_x64": (13, 9),
    "send_arm64": (13, 9), "send_x64": (13, 9),
    "cards_arm64": (14, 8), "cards_x64": (14, 8),
    "routes_arm64": (12, 10), "routes_x64": (12, 10),
    "apps_arm64": (17, 9), "apps_x64": (17, 9), "removal": (5, 6, 4),
}
GIT = ["/usr/bin/git", "--no-replace-objects"]


def require(ok, why):
    if not ok:
        raise ValueError(why)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def command(argv, timeout=60):
    return subprocess.check_output(argv, cwd=ROOT, timeout=timeout)


def revision(value):
    require(re.fullmatch("[0-9a-f]{40}", value), "commit pin")
    require(command([*GIT, "rev-parse", "--verify", value + "^{commit}"]).strip().decode() == value,
            "commit required")
    command([*GIT, "merge-base", "--is-ancestor", value, "origin/" + BRANCH])
    return value


def trusted(pin, name):
    return command([*GIT, "show", pin + ":" + PREFIX + name]).decode("utf8")


def sources(rev):
    # Enumerate ordinary blobs before reading them. Never apply checkout
    # filters, export-subst, worktree permissions or untrusted tar metadata.
    result = io.BytesIO()
    argv = [*GIT, "ls-tree", "-rlz", rev, "--", "nucleus", "core", "services", "sdk", "apps", "tests"]
    with tarfile.open(fileobj=result, mode="w") as out, subprocess.Popen(argv, stdout=subprocess.PIPE) as ls:
        raw = ls.stdout.read(MIB + 1)
        if len(raw) > MIB:
            ls.kill()
            raise ValueError("metadata cap")
        require(ls.wait(5) == 0, "git tree")
        entries = raw.rstrip(b"\0").split(b"\0")
        require(0 < len(entries) <= 4096, "file count")
        for entry in entries:
            meta, name = entry.decode("ascii").split("\t", 1)
            mode, kind, oid, size = meta.split()
            require(kind == "blob" and mode in ("100644", "100755") and
                    re.fullmatch(r"[a-zA-Z0-9_./+-]+", name) and
                    not set(name.split("/")).intersection({"", ".", ".."}), "regular file")
            item = tarfile.TarInfo(name)
            item.size = int(size)
            require(item.size <= 2 * MIB and result.tell() + item.size < 16 * MIB, "source cap")
            data = command([*GIT, "cat-file", "blob", oid])
            require(len(data) == item.size, "blob length")
            out.addfile(item, io.BytesIO(data))
    require(result.tell() <= 16 * MIB, "archive cap")
    return result.getvalue()


PROXIES = ("HTTP_PROXY", "HTTPS_PROXY", "NO_PROXY", "http_proxy", "https_proxy", "no_proxy")


def limits(kind):
    return ["--pull=never", "-i", *[v for k in PROXIES for v in ("--env", k + "=")], "--read-only", "--network", "none", "--user", "65532:65532",
            "--cpus", "2", "--memory", "2048m", "--memory-swap", "2048m", "--pids-limit", "128",
            "--ulimit", "nproc=128:128", "--ulimit", "cpu=90:90", "--ulimit",
            "fsize=33554432:33554432", "--log-driver", "none",
            "--security-opt", "no-new-privileges", "--cap-drop", "ALL",
            "--tmpfs", "/tmp:rw,nosuid,nodev,size=256m,uid=65532,gid=65532,mode=700",
            "--workdir", "/tmp", "--entrypoint", "/usr/bin/taskset"]


def validate(info, image, argv, kind):
    host, cfg = info["HostConfig"], info["Config"]
    require(info["Image"] == image and info["State"]["Status"] == "created", "container identity")
    require(cfg["User"] == "65532:65532" and cfg["Entrypoint"] == ["/usr/bin/taskset"]
            and cfg["Cmd"] == argv and cfg["OpenStdin"] and not cfg["Tty"], "invocation")
    require(not info["Mounts"] and not cfg.get("Volumes"), "unexpected mount")
    expected = ["PATH=/usr/bin:/bin", "LC_ALL=C"]
    if kind == "build":
        expected = ["PATH=/usr/local/rustup/toolchains/1.95.0-x86_64-unknown-linux-gnu/bin:/usr/bin:/bin",
                    "RUSTUP_HOME=/usr/local/rustup", "CARGO_HOME=/usr/local/cargo",
                    "RUST_VERSION=1.95.0", "LC_ALL=C", "SOURCE_DATE_EPOCH=1785715200"]
    require(sorted(cfg["Env"]) == sorted(expected + [k + "=" for k in PROXIES]), "ambient environment")
    require(host["Memory"] == host["MemorySwap"] == 2 * 1024**3 and
            host["NanoCpus"] == 2_000_000_000 and host["PidsLimit"] == 128, "resource settings")
    require(host["NetworkMode"] == "none" and host["ReadonlyRootfs"] is True and
            host["CapDrop"] == ["ALL"] and host["SecurityOpt"] == ["no-new-privileges"] and
            host["IpcMode"] == "private" and host["LogConfig"]["Type"] == "none", "isolation")
    for field in ("Privileged", "Binds", "Links", "Devices", "DeviceRequests", "DeviceCgroupRules",
                  "PortBindings", "CapAdd", "VolumesFrom", "PublishAllPorts", "PidMode", "ExtraHosts"):
        require(not host.get(field), "unexpected " + field)
    require(host["Tmpfs"] == {"/tmp": "rw,nosuid,nodev,size=256m,uid=65532,gid=65532,mode=700"},
            "scratch policy")


def execute(pin, images, kind, call, data, directory, label, journal):
    image = images[kind]["id"]
    require(re.fullmatch("sha256:[0-9a-f]{64}", image), "OCI pin")
    program = (trusted(pin, "guard.py") + "\n" + trusted(pin, kind + ".py") +
               "\nguard(" + repr(images[kind]["tools"]) + ")\n" + call)
    args = ["-c", "0,1", "/usr/bin/prlimit", "--as=2147483648:2147483648", "--",
            "/usr/bin/python3", "-I", "-B", "-c", program]
    identifier = command([*DOCKER, "create", *limits(kind), image, *args]).decode().strip()
    require(re.fullmatch("[0-9a-f]{64}", identifier), "container ID")
    record = {"phase": label, "input": sha(data), "program": sha(program.encode()), "id": identifier}
    journal.append(record)
    try:
        info = json.loads(command([*DOCKER, "inspect", identifier]))[0]
        validate(info, image, args, kind)
        record["limits"] = {k: info["HostConfig"][k] for k in (
            "Memory", "MemorySwap", "NanoCpus", "PidsLimit", "Ulimits", "Tmpfs")}
        result = bounded_start(identifier, data, directory, label, record)
        status = json.loads(command([*DOCKER, "inspect", identifier]))[0]["State"]
        record.update(exit=status["ExitCode"], oom=status["OOMKilled"], output=sha(result))
        require(status["Status"] == "exited" and status["ExitCode"] == record["client"] == 0
                and not status["OOMKilled"], label + " failed")
        return result
    finally:
        # Only the just-created, disposable container, including on timeout.
        command([*DOCKER, "rm", "-f", identifier])


def bounded_start(identifier, data, directory, label, record):
    start = time.monotonic()
    with os.fdopen(os.memfd_create("lab-input"), "w+b") as f, selectors.DefaultSelector() as sel:
        f.write(data)
        f.seek(0)
        proc = subprocess.Popen([*DOCKER, "start", "-ai", identifier], stdin=f,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        out, err = bytearray(), bytearray()
        sel.register(proc.stdout, selectors.EVENT_READ, (out, 20 * MIB))
        sel.register(proc.stderr, selectors.EVENT_READ, (err, 256 * 1024))
        try:
            while sel.get_map():
                require(time.monotonic() - start < 130, "wall time")
                for key, _ in sel.select(0.5):
                    block = os.read(key.fd, 65536)
                    if not block:
                        sel.unregister(key.fd)
                        continue
                    buf, cap = key.data
                    require(len(buf) + len(block) <= cap, "output cap")
                    buf.extend(block)
            record["client"] = proc.wait(3)
            return bytes(out)
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(3)
            record["elapsed"] = round(time.monotonic() - start, 3)
            (directory / (label + ".log")).write_bytes(err)
            (directory / (label + ".out")).write_bytes(out)


def main(controller, source, arch, scenario):
    require(Path.cwd() == ROOT and platform.system() == "Linux", "cloud lab only")
    for name in ("DOCKER_HOST", "DOCKER_CONTEXT", "DOCKER_TLS", "DOCKER_TLS_VERIFY", "DOCKER_CERT_PATH"):
        os.environ.pop(name, None)
    require(command([*GIT, "branch", "--show-current"]).decode().strip() == BRANCH, "wrong branch")
    require("name=rootless" in json.loads(command([*DOCKER, "info", "--format", "{{json .SecurityOptions}}"])),
            "rootless managed Docker")
    pin, rev = revision(controller), revision(source)
    require(globals().get("TRUSTED_PIN") == pin, "use the pinned bootstrap")
    require(arch in ("arm64", "x86_64") and scenario in CAPTURES, "profile")
    images = json.loads(trusted(pin, "images.json"))
    require(images["build"]["id"] != images["launch"]["id"], "image separation")
    nonce = secrets.token_hex(4)
    second = secrets.token_hex(4)
    volume = secrets.token_hex(16)
    require(nonce != second, "challenge collision")
    directory = WORK / (rev[:12] + "-" + arch + "-" + scenario + "-" + nonce)
    directory.mkdir(mode=0o700, parents=True, exist_ok=False)
    print(directory, flush=True)
    records = []
    summary = dict(source=rev, controller=pin, arch=arch, scenario=scenario, nonce=nonce, second=second, volume=volume,
                   images=images, runner=platform.uname()._asdict(),
                   os=platform.freedesktop_os_release()["PRETTY_NAME"],
                   docker=command([*DOCKER, "version", "--format", "{{.Server.Version}}"]).decode().strip(),
                   records=records, passed=False)
    try:
        src = sources(rev)
        packer = command([*GIT, "show", pin + ":tools/rar-lab/modern/boot_image.py"]).decode()
        routes = scenario in ("routes_arm64","routes_x64")
        cards = scenario in ("cards_arm64","cards_x64")
        pack = scenario in ("pack_arm64","pack_x64")
        look = scenario in ("look_arm64","look_x64")
        sends = scenario in ("send_arm64","send_x64")
        clients = scenario == "clients"
        devices = scenario in ("keys_arm64", "keys_x64", "type_arm64", "type_x64")
        optional = devices or pack or routes or cards or sends or look or clients or scenario in ("apps_arm64", "apps_x64", "removal")
        extra = (",False,False,True" if scenario == "seat" or devices else
                 ",False,True" if clients else ",True" if scenario == "recovery" else "")
        images_out = [execute(pin, images, "build", f"build({arch!r},{packer!r},{optional!r}{extra})", src, directory,
                              "build-" + suffix, records) for suffix in ("a", "b")]
        blob = images_out[0]
        require(blob == images_out[1] and 1024 <= len(blob) <= 16 * MIB, "reproducibility")
        call = f"launch({arch!r},{scenario!r},{sha(blob)!r},{nonce!r},{second!r},{volume!r})"
        tokens = [nonce, second] if scenario in ("persistence", "session", "recovery", "seat") or optional else [nonce]
        if clients or scenario == "removal":
            third = secrets.token_hex(4)
            tokens = [nonce, second, third]
            require(len(set(tokens)) == 3, "removal collision")
            summary.update(third=third)
            native = [execute(pin, images, "build", f"build({arch!r},{packer!r},False{extra})", src,
                              directory, "native-" + suffix, records) for suffix in ("a","b")]
            other = native[0]
            require(other == native[1] and 1024 <= len(other) <= 16*MIB and other != blob,
                    "native reproduction")
            profile = ", True" if clients else ""
            call = trusted(pin, "removal.py") + "\n" + (
                f"removal({arch!r}, {len(blob)}, {(sha(blob),sha(other))!r}, {tokens!r}, {volume!r}{profile})")
            blob += other
        elif scenario == "seat":
            call = trusted(pin, "seat.py") + "\n" + call
        elif devices:
            call = trusted(pin, "seat.py") + "\n" + trusted(pin, "device_apps.py") + "\n" + call
        elif optional:
            name = "packing.py" if pack else "look.py" if look else "sends.py" if sends else "postcards.py" if cards else "routes.py" if routes else "app_frames.py"
            call = trusted(pin, name) + "\n" + call
        forwarding = scenario in ("forward","refuse","withdraw")
        if forwarding or scenario in ("pair", "offline", "decline", "silent", "unpaired", "lostreceipt",
                        "localtimeout", "offertimeout"):
            peer = "arm64" if arch == "x86_64" else "x86_64"
            third, other_volume = secrets.token_hex(4), secrets.token_hex(16)
            tokens = [nonce, second, third]
            require(len(set(tokens)) == 3 and volume != other_volume, "pair collision")
            summary.update(peer=peer, third=third, other_volume=other_volume, paired_review=1)
            others = [execute(pin, images, "build", f"build({peer!r},{packer!r})", src,
                              directory, "peer-" + suffix, records) for suffix in ("a","b")]
            other = others[0]
            require(other == others[1] and 1024 <= len(other) <= 16*MIB
                    and len(blob) + len(other) <= 20*MIB, "peer reproduction")
            call = trusted(pin, "pair.py") + "\n" + (
                f"pair({arch!r}, {len(blob)}, {(sha(blob),sha(other))!r}, "
                f"{tokens!r}, {(volume,other_volume)!r}, {scenario!r})")
            if forwarding:
                writer = secrets.token_hex(4)
                tokens = [writer,*tokens]
                require(len(set(tokens))==4, "writer collision")
                both = [execute(pin, images, "build", f"build({arch!r},{packer!r},True)", src,
                                directory, "writer-"+suffix, records) for suffix in ("a","b")]
                require(both[0]==both[1] and 1024<=len(both[0])<=16*MIB and both[0]!=blob,
                        "writer reproduction")
                originals = (blob,other,both[0])
                compact = [b.rstrip(b"\0") if isa=="x86_64" else b
                           for b,isa in zip(originals,(arch,peer,arch),strict=True)]
                sizes = tuple(map(len,compact))
                blob = b"".join(compact)
                require(min(sizes)>=1024 and len(blob)<=20*MIB, "forward input")
                summary.update(writer=writer,packed=sizes)
                stamps = tuple(map(sha,originals))
                call = "\n".join(trusted(pin, n) for n in ("sends.py","pair.py","forward.py")) + (
                    f"\nforward({arch!r}, {sizes!r}, {stamps!r}, {tokens!r}, "
                    f"{(volume,other_volume)!r}, {scenario!r})")
            else:
                blob += other
        result = execute(pin, images, "launch", call, blob, directory, "launch", records)
        boots = json.loads(result)
        require(len(boots) == len(tokens) == len(CAPTURES[scenario]), "boot count")
        for boot, token, count in zip(boots, tokens, CAPTURES[scenario], strict=True):
            serial = base64.b64decode(boot["serial"], validate=True)
            print("guest", boot["status"], repr(serial[-1400:]), repr(boot["stderr"][:512]))
            require(boot["complete"] is True and boot["status"] == 0 and
                    b"RAR-PANIC:" not in serial and
                    [line for line in serial.splitlines() if line.startswith(b"RAR-CHALLENGE:")]
                    == [b"RAR-CHALLENGE:" + token.encode()], "guest completion")
            require(len(boot["frames"]) == count, "capture count")
        summary["passed"] = True
    finally:
        (directory / "run.json").write_text(json.dumps(summary, indent=2) + "\n")


if __name__ == "__main__":
    main(*sys.argv[1:])
