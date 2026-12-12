# Compatibility reference cases

Original RAR test data under the repository license. See
[the format specification](../../docs/interfaces/universal-formats-v0.md).
These files are test vectors for a removable application layer. No foreign
kernel, framework, libc, device driver, SDK binary or reference VM is used.
Hex files are immutable test inputs in source form, each ending in LF.

The pinned offline build image runs Python 3 with isolation and bytecode
cache disabled. Regenerate in memory and compare every byte with

```
python3 -I -B tests/compat/fixtures.py
```

Use the same invocation with --emit for a bounded JSON mapping of name to
lowercase hex. The generator takes no executable or certificate input.
The Python standard library supplies independent integer arithmetic, hashing,
raw DEFLATE, CRC and ZIP readback on the host. No Python, zlib or external
cryptographic implementation is used by the target. The synthetic publisher
is reproducible and public. Anyone can sign with this fixture. Never enroll
it on a device or grant it access to owner data.

Initial cases include pinned DER, public SubjectPublicKeyInfo, a signature,
a detached structurally invalid program for separation of signature and
loader tests, an archive with two entries, two signed negative archives,
and a content digest crossing a 1 MiB boundary. The separate host check
used OpenSSL to verify the self-signature and detached assertion. The
signed archive case tests the container. Only a subsequently validated
manifest and program can form a runnable app.

The original assembler in dalvik.py, the AXML writer in axml.py and
the position-independent ELF writer in library.py use public formats.
examples.py declares a walk log that saves distance, a second version with
a different step and callback label, and a third version with an altered
native operation. Both 64-bit ABI directories are included in each build.
The separate Reading List application counts pages and shows a progress
indicator. These are small independently authored compatibility examples,
not ports of existing applications. They are never invoked on the host.
The structure.py oracle uses Python's ZIP reader, host binutils readelf
and OpenSSL to examine the exact signed bytes.

The Linux encoders in programs.py generate standalone little-endian static
ELF programs for AMD64 and AArch64 (suffix x or a). Each companion _sig
file is a detached statement. The initial process ABI uses no C library.
The programs cover the following behaviors.

| Application | Observable operation |
| --- | --- |
| journal and journal2 | Display prior entries, accept a line, append, sync, echo and wait again, with changed wording in the update |
| family | Clone, copy private memory, inherit a shared file position, wait, verify exit status and display ABC |
| coast | Query a virtual 128 by 80 XRGB display, decompress original artwork in application code, repaint on input |
| inspect | Probe private files, dup, stat, seek, short reads, EOF, break and refused operations |
| spin and fault | Exhaust an instruction quota or write to an immutable mapping |
| stop | Observe no completed child, cancel it, collect signal status |

The independent check in structure.py uses readelf and OpenSSL and
reconstructs the expected SHA-256 for each pixel buffer from run data.
process.rs compares machine state and the externally visible effects.
The slow consumer test filled the output buffer and initially caught a
short-write assumption in the journal. The original program now loops
over a write's unconsumed suffix and rejects failed writes. All tests run
on synthetic data. Only RAR's software CPU sees the foreign instructions.

A third signed Android application, Pocket card, uses EditText, two
content views, a private string preference, its own Back callback and
a denied-storage branch. Malformed publication cases keep a valid DEX
checksum and APK signature while changing a method kind, descriptor,
declared interface, required superclass call, field type or JNI export.
Separate applications request a different runtime library name, divide by
zero or recurse on a button press. The host checks that each failure stays
with the original invocation. The activity test sweeps every instruction
budget through a complete button action and compares both execution paths.

The read-only creation sample tests persistence on close before an abort.
A separately signed Linux statement asks for a notification scope outside
the platform's current ABI. It must fail before it can open a session.

### Compiler-generated Sum

[Compiler ABI contract](../../docs/interfaces/compiler-abi-v0.md) and
[build measurements](../../docs/evidence/adaptive/checksum-build.json).
The two original source files checksum.rs and checksum.ld are project
test data with the same rights as the rest of this repository. No new
license grant or vendor application is included. Use the exact offline
[build image](../../tools/rar-lab/adaptive/images.json), ID
`sha256:3813b1bb21a1f3ade16df5f0132c721f3494a2a7886a1a6e44b15cd7cb7f761b`,
under the approved build isolation, limits, read-only base and tmpfs.
The image supplies Rust 1.95.0 and rust-lld under the compiler licenses
recorded in the lab guide. No host SDK or platform libraries go into
the applications. Do not execute or install the outputs.

Within that sandbox, `python3 -I -B tests/compat/compiler.py` compares both
independent builds for every variant, checks the result against each
hex file and prints the exact tool, source and output digests. The generator
in fixtures.py uses this same pinned build environment. Add --listing to
compiler.py to inspect the assembly. The triples are x86_64-unknown-none
and aarch64-unknown-none, the linker script is checksum.ld, and only the
second revision has --cfg version2. The compiler emits an object without
startup files. The static executable uses the Linux process and syscall
conventions for read, write and exit. Its machine code has no dependency
on a kernel, C library, native RAR API or imported loader. A first build
with an implicit counter overflow panic was rejected before signing.
A checked byte counter handles that case explicitly.

The application requests view only. It writes a prompt and a newline
to stdout. It hashes up to 255 bytes before LF or EOF in 32-byte chunks,
including NUL and CR. Bytes after LF in the last chunk are unused.
The hexadecimal output has eight uppercase digits, two spaces, a
three-digit decimal length, a space, `bytes` and LF. Empty input at EOF
uses the initial value. The update uses a different initial value.
The 256th non-LF byte is an error on stderr with exit status 65. Read or
write failure exits with 74. An invalid process entry check exits with 70.
The signed input is the unmodified stripped output, including the
resident header table. The two linker sections for DATA and BSS share a
single non-executable writable load.

## Compiled checklist

[Packing List](../../docs/interfaces/packing-list-v0.md) uses another
original freestanding Rust source, packing.rs, under the same project
terms and the same isolated compiler procedure as Checksum. Pass
`--packing` to compiler.py to verify each of packx, packa, pack2x and
pack2a and print the [input and build hashes](../../docs/evidence/adaptive/packing-build.json).
Add `--listing` to inspect the emitted instructions. Disable jump tables
for these four builds. The static program verifier requires direct
branch targets and checks both arms. Do not patch the results. The one
experimental registration declares view and private storage only.

The CPU tests check partial writes, flag behavior, false conditional
moves with unmapped sources, register 31, integer products, signed loads,
bitfield insertion and reserved encodings. packing_abi.rs supplies an
independent service oracle. It compares registers and costs at each step
and memory at every call and periodic checkpoints. packing_engine.rs
runs both executables through the process and storage services with
fragmented commands, malformed files, invalid Unicode, output pressure,
interruptions and receipt faults. packing_guard.rs and packing_wire.rs
challenge the native shell with forged transcripts, unrelated changes,
stale commands, denial, uncertain writes, cross-account access and
downgrade. The terminal and widget routes consume the same executable
and commit at the same file boundary.
