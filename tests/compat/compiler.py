"""Offline compiler oracle for original freestanding Linux ABI console applications.

Use in a pinned build container, never in a launch container. No produced
program, object file or shared library is executed. No target OS inputs.
"""
from hashlib import sha256
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent
TOOL = Path("/usr/local/rustup/toolchains/1.95.0-x86_64-unknown-linux-gnu")
RUSTC = TOOL / "bin/rustc"
LLD = TOOL / "lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld"
READELF = Path("/usr/bin/readelf")
FLAGS = ["--edition=2024", "--crate-type=lib", "--emit=obj,asm", "-Dwarnings",
         "-Copt-level=s", "-Cpanic=abort", "-Ccodegen-units=1", "-Cno-redzone=yes",
         "-Crelocation-model=static", "-Cdebuginfo=0", "-Coverflow-checks=yes"]
LINK = ["-flavor", "gnu", "--threads=1", "-static", "--no-undefined", "--gc-sections",
        "--strip-all", "--build-id=none", "-z", "max-page-size=4096", "-z", "noexecstack"]


def check(condition, msg):
    if not condition:
        raise ValueError(msg)


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def guard():
    check(sys.flags.isolated and not sys.flags.optimize, "python mode")
    check(os.getuid() == os.getgid() == 65532 and Path.cwd() == Path("/tmp"), "user")
    check(os.statvfs("/").f_flag & os.ST_RDONLY and
          set(os.listdir("/sys/class/net")) == {"lo"}, "container")
    check(0 < os.statvfs("/tmp").f_blocks * os.statvfs("/tmp").f_frsize <= 268435456, "tmp")
    for kind, upper in [(resource.RLIMIT_AS, 2147483648), (resource.RLIMIT_CPU, 90),
                        (resource.RLIMIT_NPROC, 128), (resource.RLIMIT_FSIZE, 33554432)]:
        check(0 < resource.getrlimit(kind)[0] <= upper, "bounds")
    check(digest(RUSTC) == "bff349e72704ff70bc08a234a3847338e797065bbedde5e556808bc87b7bf7c6"
          and digest(LLD) == "60f305b55da767671e895b231e0c78e87f4ccbf790d7181842039c53bb60281c",
          "compiler identity")


def invoke(work, tool, *args):
    check(tool in (RUSTC, LLD, READELF), "tool")
    return subprocess.check_output([tool, *args], cwd=work, timeout=20, stdin=subprocess.DEVNULL,
                                   env={"LC_ALL":"C", "PATH":"/usr/bin:/bin",
                                        "SOURCE_DATE_EPOCH":"1785715200"})


def build(isa, version, application="checksum"):
    check(application in ("checksum", "packing") and version in (1, 2)
          and isa in ("aarch64", "x86_64"), "application")
    obj = application + ".o"
    target = isa + "-unknown-none"
    with tempfile.TemporaryDirectory(dir="/tmp") as path:
        work = Path(path)
        extra = ["--cfg", "version2"] if version == 2 else []
        if application == "packing":
            # Both execution engines require statically known branch targets.
            extra.append("-Cjump-tables=no")
        invoke(work, RUSTC, *FLAGS, "--target", target, *extra, ROOT/(application+".rs"))
        symbols = invoke(work, READELF, "-Ws", obj)
        unresolved = [line for line in symbols.splitlines() if b" UND " in line and
                      not line.lstrip().startswith(b"0:")]
        check(b"_start" in symbols and b" "+application.encode()+b"\n" in symbols and not unresolved,
              "unexpected object dependencies " + str(unresolved))
        invoke(work, LLD, *LINK, "-T", ROOT/"checksum.ld", obj, "-o", "sum.elf")
        raw = (work/"sum.elf").read_bytes()
        check(0 < len(raw) <= 16384 and raw[:7] == b"\x7fELF\x02\x01\x01", "ELF size")
        report = invoke(work, READELF, "-WhlSsr", "sum.elf")
        expected = 183 if isa=="aarch64" else 62
        check(int.from_bytes(raw[18:20],"little")==expected and
              b"EXEC (Executable file)" in report and report.count(b"LOAD")==3 and
              b"PHDR" in report and b"GNU_STACK" in report and
              b"There are no relocations" in report and
              not any(name in report for name in (b"INTERP",b"DYNAMIC",b" TLS ",b" UND ",
                                                   b".symtab",b".dynsym",b"RWE")), "ELF policy")
        return raw, (work/(application+".s")).read_bytes()


def outputs(application="checksum"):
    guard()
    for isa, suffix in [("x86_64","x"), ("aarch64","a")]:
        previous = None
        for version in (1,2):
            raw, listing = build(isa, version, application)
            check(0 < len(listing) < 65536, "assembly size")
            check((raw,listing)==build(isa, version, application), "reproduction")
            check(previous!=raw, "unchanged revision")
            previous = raw
            name = ("sum" if application == "checksum" else "pack") + ("2" if version==2 else "") + suffix
            yield name, isa, version, raw, listing


def vectors(key):
    from packages import statement
    for app, label, rights in (("checksum","sum",1), ("packing","packing",3)):
        for name, _, version, raw, _ in outputs(app):
            yield name, raw
            yield name+"_sig", statement(key, raw, "org.example."+label, version, rights)


if __name__ == "__main__":
    check(sys.argv[1:] in ([],["--listing"],["--packing"],["--packing","--listing"]),"arguments")
    program = "packing" if "--packing" in sys.argv else "checksum"
    assembly = "--listing" in sys.argv
    results = []
    for name, isa, version, raw, listing in outputs(program):
        if assembly:
            if version == 1:
                print(isa,listing.decode("ascii"),sep="\n")
        else:
            check((ROOT/(name+".hex")).read_bytes()==raw.hex().encode()+b"\n", name)
        results.append(dict(isa=isa, version=version, builds=2, size=len(raw),
                            sha256=sha256(raw).hexdigest(), assembly=sha256(listing).hexdigest()))
    if not assembly:
        print(json.dumps(dict(inputs={p.name:digest(p) for p in (
              RUSTC,LLD,READELF,ROOT/(program+".rs"),ROOT/"checksum.ld",ROOT/"compiler.py")},
              compiler=FLAGS + (['-Cjump-tables=no'] if program == 'packing' else []),
              linker=LINK, outputs=results), indent=2))
