"""Pure lab boundary checks. No Docker, compiler, emulator or guest."""
import json
from pathlib import Path
import unittest

HERE = Path(__file__).parent
scope = {"__name__": "data_only"}
for name in ("guard", "build", "launch", "controller"):
    path = HERE / (name + ".py")
    exec(compile(path.read_text(), str(path), "exec"), scope)


class Lab(unittest.TestCase):
    def test_session(self):
        frames, capture = scope["session_frames"](b"feedc0de")
        self.assertEqual(len(frames),39)
        self.assertEqual(sorted(capture),[3,5,14,35,36,38])
        payloads = (HERE.parents[2] / "tests/adaptive/session.hex").read_text().splitlines()
        self.assertEqual([frame.hex() for frame in frames], payloads)

    def test_profiles(self):
        for arch in ("arm64", "x86_64"):
            args = scope["profile"](arch)
            self.assertEqual(args[args.index("-nic") + 1], "none")
            self.assertEqual(args[args.index("-accel") + 1], "tcg,tb-size=32")
            self.assertEqual(args[args.index("-sandbox") + 1],
                             "on,obsolete=deny,elevateprivileges=deny,spawn=deny,resourcecontrol=deny")
            if arch == "x86_64":
                self.assertIn("if=ide,format=raw,file=/tmp/boot.bin,media=disk",args)
                self.assertNotIn("/tmp/input.bin"," ".join(args))
            for bad in ("snapshot=on", "/dev/", "-netdev", "-virtfs", "hostfwd", "kvm", "usb-host", "tcp:", "udp:"):
                self.assertNotIn(bad, " ".join(args))
        for bad in ("amd64", "arm", "x86_64 -device", "", "../"):
            with self.assertRaises(ValueError):
                scope["profile"](bad)

    def test_framing(self):
        elf = bytearray(1024)
        elf[:7] = b"\x7fELF\x02\x01\x01"
        elf[16:20] = b"\x02\x00\xb7\x00"
        scope["artifact"]("arm64", elf, scope["sha"](elf))
        for arch, data, identity in (("x86_64", elf, elf), ("arm64", elf, elf[:256]),
                                     ("arm64", elf[:512], elf[:512]), ("arm64", bytes(1024), bytes(1024))):
            with self.assertRaises(ValueError):
                scope["artifact"](arch, data, scope["sha"](identity))

    def test_container(self):
        host = dict(NetworkMode="none", ReadonlyRootfs=True, CapDrop=["ALL"],
                    SecurityOpt=["no-new-privileges"], IpcMode="private", LogConfig=dict(Type="none"),
                    Memory=2**31, MemorySwap=2**31, NanoCpus=2_000_000_000, PidsLimit=128,
                    Tmpfs={"/tmp": "rw,nosuid,nodev,size=256m,uid=65532,gid=65532,mode=700"})
        env = ["PATH=/usr/bin:/bin", "LC_ALL=C"] + [k + "=" for k in scope["PROXIES"]]
        cfg = dict(User="65532:65532", Entrypoint=["/usr/bin/taskset"], Cmd=["fixed"],
                   OpenStdin=True, Tty=False, Env=env)
        info = dict(State=dict(Status="created"), Mounts=[], Image="pinned", HostConfig=host, Config=cfg)

        def validate(item):
            scope["validate"](item, "pinned", ["fixed"], "launch")

        validate(info)
        for key, value in (("Memory", 0), ("NetworkMode", "bridge"), ("CapAdd", ["SYS_ADMIN"]),
                           ("Privileged", True), ("Devices", ["/dev/test"]), ("Tmpfs", {}),
                           ("ReadonlyRootfs", False), ("PidsLimit", -1), ("Binds", ["/"])):
            with self.assertRaises(ValueError):
                validate(dict(info, HostConfig=dict(host, **{key: value})))
        for key, value in (("User", "0:0"), ("Env", env + ["TOKEN=secret"]), ("Cmd", ["shell"])):
            with self.assertRaises(ValueError):
                validate(dict(info, Config=dict(cfg, **{key: value})))
        with self.assertRaises(ValueError):
            validate(dict(info, Mounts=["home"]))
        images = json.loads((HERE / "images.json").read_text())
        self.assertNotEqual(images["build"]["id"], images["launch"]["id"])


if __name__ == "__main__":
    unittest.main()
