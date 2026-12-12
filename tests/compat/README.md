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
