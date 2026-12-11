"""Fixed compiler recipe. No build scripts, host crates or candidate tools."""
import io
import tarfile
import time

# Separate RX, R and RW segments. 4K page granularity on both ISAs.
SCRIPT = """
ENTRY(_start)
PHDRS {
    text PT_LOAD FLAGS(5);
    ro PT_LOAD FLAGS(4);
    data PT_LOAD FLAGS(6);
}
SECTIONS {
    . = BASE;
    .text : { KEEP(*(.entry)) *(.text .text.*) } :text
    . = ALIGN(4096);
    __text_end = .;
    .rodata : { *(.rodata .rodata.* .srodata.*) } :ro
    . = ALIGN(4096);
    __ro_end = .;
    .data : { *(.data .data.* .sdata.* .got .got.*) } :data
    .bss (NOLOAD) : { *(.bss .bss.* .sbss.* COMMON) } :data
    . = ALIGN(4096);
    __image_end = .;
    /DISCARD/ : { *(.eh_frame* .note* .comment*) }
}
"""


def run(argv):
    # No concurrent build steps. Use a hard address-space ceiling and
    # additionally track aggregate resident usage of compiler and linker.
    proc = subprocess.Popen(["/usr/bin/prlimit", "--as=1610612736:1610612736", "--", *argv],
                            stdin=subprocess.DEVNULL, stdout=sys.stderr, start_new_session=True)
    deadline = time.monotonic() + 75
    high = 0
    try:
        while proc.poll() is None:
            rss = 0
            for status in Path("/proc").glob("[0-9]*/status"):
                try:
                    for line in status.read_text().splitlines():
                        if line.startswith("VmRSS:"):
                            rss += int(line.split()[1])
                except ProcessLookupError:
                    continue
                except FileNotFoundError:
                    continue
            high = max(high, rss)
            check(high < 1700 * 1024 and time.monotonic() < deadline, "compiler budget")
            time.sleep(.025)
        check(proc.returncode == 0, "compiler/packer failed")
    finally:
        if proc.poll() is None:
            os.killpg(proc.pid, 9)
            proc.wait()
        print("RAR-LAB:resident-kib", high, "status", proc.returncode, file=sys.stderr)


def build(arch, packer):
    resource.setrlimit(resource.RLIMIT_AS, (256 * 1024**2, 2147483648))
    src = sys.stdin.buffer.read(16777217)
    check(0 < len(src) <= 16777216, "source cap")
    with tarfile.open(fileobj=io.BytesIO(src), mode="r:") as archive:
        for member in archive:
            parts = member.name.split("/")
            check(member.isfile() and parts[0] in ("core", "services", "apps", "sdk", "nucleus",
                                                   "tests") and
                  not set(parts).intersection({"", ".", ".."}), "source path")
            target = Path(member.name)
            target.parent.mkdir(parents=True, exist_ok=True)
            with target.open("xb") as f:
                f.write(archive.extractfile(member).read())
    check(arch in ("x86_64", "arm64"), "CPU")
    isa = "aarch64" if arch == "arm64" else "x86_64"
    common = ["rustc", "--edition", "2024", "-Copt-level=2", "-Cpanic=abort",
              "-Ccodegen-units=1",
              "-Clinker=/usr/local/rustup/toolchains/1.95.0-x86_64-unknown-linux-gnu/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld", "-Cdebuginfo=0", "-Cstrip=symbols", "-Cno-redzone=yes",
              "-Coverflow-checks=yes", "--remap-path-prefix=/tmp=rar"]
    elf = common + ["--target", isa + "-unknown-none", "-Crelocation-model=static",
                    "-Ccode-model=small", "-Clink-arg=-zmax-page-size=4096",
                    "-Clink-arg=--threads=1", "-Clink-arg=-Tlayout.ld"]
    Path("layout.ld").write_text(SCRIPT.replace("BASE", "0x400000"))
    run([*elf, "apps/adaptive/main.rs", "-o", "application.elf"])
    if arch == "arm64":
        Path("layout.ld").write_text(SCRIPT.replace("BASE", "0x40080000"))
        run([*elf, "nucleus/adaptive/arm64.rs", "-o", "guest.bin"])
    else:
        run([*common, "--target", "x86_64-unknown-uefi", "-Clink-arg=/timestamp:0",
             "-Clink-arg=/DEBUG:NONE", "--cfg", "rar_platform", "--cfg", "rar_adaptive",
             "--cfg", 'rar_profile="normal"', "nucleus/foundation/main.rs", "-o", "boot.efi"])
        # Host packer comes exclusively from the reviewed controller object.
        module = {"__name__": "trusted_fat16"}
        exec(compile(packer, "<trusted_fat16>", "exec"), module)
        Path("guest.bin").write_bytes(module["expected"](Path("boot.efi").read_bytes()))
    blob = Path("guest.bin").read_bytes()
    check(0 < len(blob) <= 16777216, "artifact size")
    sys.stdout.buffer.write(blob)
