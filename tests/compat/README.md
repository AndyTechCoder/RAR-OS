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
