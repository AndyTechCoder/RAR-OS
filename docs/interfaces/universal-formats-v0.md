# Universal application formats v0

Private development draft. This is the admission contract for the
[optional runtime](runtime-isolation-v0.md). A separate read-only reviewer
specified externally observable format and execution requirements from
public specifications before implementation. The branch writer implements
those requirements and supplies original applications and conformance
vectors. Neither role uses Android, Linux, ART, AOSP, platform library
source, reverse-engineered code or an imported parser. Test generators are
host-only RAR tools. Synthetic signing fixtures are public test material.

## Source standards

- PKWARE APPNOTE 6.3 and RFC 1951 for ZIP32 and DEFLATE.
- Android's public APK Signature Scheme v2 format, RFC 8017 sections 8.2
  and 9.2, RFC 5280 certificate and SubjectPublicKeyInfo structure.
- Android developer manifest, Activity, widget and app permission reference.
  Android DEX format and Dalvik bytecode documentation, version 035,
  SHA-1 per FIPS 180-4 and Adler-32 per RFC 1950. The latter checksums
  detect format corruption. Trust rests on signed SHA-256 measurements.
- Java Native Interface Specification chapters 2 and 4.
- System V gABI ELF and AMD64 psABI, Arm AAELF64 and AAPCS64, Arm A64
  instruction set, Intel Software Developer's Manual volumes 1 and 2.
  System call conventions and behavior follow public Linux man-pages.

## Authentication and archives

One application per immutable byte slice. Check bounds and framing before
parsing variable fields. Keep ownership with the authenticated input for
the lifetime of every borrowed view. A package identifier or matching
filename confers no authority. Limit a ZIP to 4 MiB and 64 regular entries.
Use a terminal single-disk ZIP32 EOCD with an adjacent central directory
and no trailing bytes. Reject ambiguous directory candidates, aliases,
symlinks, conflicting metadata, overlapping records, traversal, encryption,
unknown features and capacity overruns. Validate local names, flags,
sizes, data boundaries and CRC-32. Bound decompression output and work
even for an authenticated publisher. The initial supported entries use
ASCII paths, no data descriptor, STORED or raw DEFLATE. No host paths.

Require both APK signing-block sizes, final APK Sig Block 42 marker and
one v2 pair 0x7109871a. Lengths of pairs include the ID and exclude the
64-bit length. Nested sequences and records have 32-bit lengths. Exactly
one signer and algorithm 0x0103, RSA-2048 PKCS#1 v1.5 with SHA-256 and
public exponent 65537. Match the signer public key to the certificate SPKI.
An explicit, enrolled SHA-256 digest pins the exact DER certificate. No
CA, implicit trust on first use, additional signature scheme, algorithm
downgrade or signer rotation. Verify the exact contents of signedData.
Compare the stored digest to the independently recomputed APK content
digest over the prefix, directory and EOCD with its directory offset
replaced by the signing-block start. Chunk each region separately in
pieces of at most 1 MiB. Hash 0xa5, LE32 length and data per chunk,
then 0x5a, LE32 count and the ordered hashes. All variable fields must
be consumed. Unknown attributes or required schemes fail closed.

A Linux ELF has no inherent publisher identity. Require an independently
signed RAR statement with its full digest, package identity, CPU,
generation and requested capabilities. Bind publisher to exact enrolled
certificate, origin and package name. Recheck the envelope and source
measurement when reloading an installed program. A signature identifies
an application. A separate user decision controls access.

## Android structure and code

Read compiled binary XML with one well-nested manifest. Validate aligned
chunks and relative string-pool offsets. Cross-check UTF-8 lengths against
UTF-16 units, enforce terminators and resource-map identities. Validate
attribute offsets from the element extension, namespace URI, typed values
and uniqueness. Require an unqualified package, versionCode, explicit SDK
range and resolvable exported MAIN/LAUNCHER activity. Normalize relative
class names. Permissions request only explicitly supported operations.
Unknown components, conflicting raw and typed values, or unsupported
resource references cannot expand authority.

Validate DEX 035 magic, 112-byte header, LE tag, SHA-1 over bytes 32 onward,
Adler-32 over bytes 12 onward, map/section extents, order and alignment.
Validate string, type, prototype, field, method and class references, MUTF-8,
bounded LEB128 and index deltas. Code is in 16-bit units. Require incoming
arguments in the high registers, receiver and argument word counts matching
prototypes, branch targets at instruction starts relative to the opcode,
immediate compatible move-result and correctly typed returns. Reject
invalid joins, bad object handles, impossible method resolution, recursive
exhaustion and unsupported instructions. A native or abstract method
cannot supply a code offset. Require real construction and lifecycle,
super calls, views, input callbacks and app-defined state transitions.

For supported native methods, load a named library from the selected ABI
directory. Resolve the exported Java symbol by class, name and signature.
Check its ELF dynamic symbol, mapped executable range, ABI and call
convention. Use opaque, invocation-scoped JNI arguments. Do not expose
a pointer, native syscall, unimplemented import or host loader. On x86-64
the third and fourth integer arguments arrive in EDX and ECX and result
in EAX. On AArch64 these are W2, W3 and W0.

## Linux structure and code

Use little-endian ELF64 ET_EXEC for EM_X86_64 or EM_AARCH64, System V
or Linux ABI, no program interpreter, writable executable pages or
executable stack. Static programs may be stripped. Validate all load
ranges, congruence, alignment, memory lengths, overlapping permissions,
file-backed executable entry point and zero fill before first execution.
Set SP aligned to 16 bytes with argc, terminated argv and envp, auxiliary
entries and AT_NULL. Fetch only executable bytes. Model integer widths,
flags, branches, stack and return addresses in bounded software state.
Never turn an input value into a host pointer. Meter each instruction,
including branches and failures. The process owns a private bounded
descriptor table and isolated data. No passthrough to its surrounding OS.

Implement the public Linux syscall calling conventions. On x86-64 use
RAX with RDI, RSI, RDX, R10, R8, R9. On AArch64 use X8 with X0 through X5.
Return the value or negative errno in RAX or X0. Test partial reads,
EOF, consumer backpressure, scoped file operations, stale handles,
unsupported calls, identity, exit, independent memory and fault containment.
A process launcher alone does not imply fork. Check both return values,
address-space isolation, shared open descriptions and wait status before
offering a clone profile. Terminal output alone is insufficient evidence
of graphics ABI compatibility.

## Validation and replacement

A replacement reader must agree on both accepted and refused bytes.
Require byte mutations in instructions, callback bodies and native
operands to change observable behavior with valid updated signatures.
Exercise truncated and oversized structures, integrity substitutions,
invalid code, denial and quota exhaustion. Refuse unknown required
features without side effects. Keep supported opcode, system call, SDK,
ABI, quota, graphics, package and application inventories alongside
measured test results. Future format versions require a new reader.
Do not rewrite an installed package to migrate a parser.

### Exact test profile constraints

The pinned leaf is self-signed RSA-SHA256 v3 without extensions, with
a positive serial and two UTCTime fields. No wall-clock trust assertion.
Validity is fixed by the active lab enrollment. For a production source,
certificate policy, reliable time and rollback-resistant revocation
must be supplied separately. This test profile refuses archive comments,
optional extra fields, split archives, ZIP64, duplicate case-folded paths,
more than 4 MiB of aggregate output or an individual file larger than 1 MiB.
Records are packed in directory order with no orphan local records.
An uncompressed entry has equal encoded and plain lengths.

Linux enrollment uses the same explicit public test certificate policy.
A 128-byte detached record begins with the eight bytes RARELF00.
Little-endian u16 machine at 8, u16 rights at 10, u32 version at 12,
SHA-256 of the exact executable at 16, enrolled DER digest at 48 and
a nonempty ASCII package identifier at 80, padded with zero to 128.
The adjacent 256-byte RSA signature covers the bytes of the ASCII
domain RAR-LINUX-EXEC-0 with a trailing NUL followed by that record.
Refuse an unknown right, publisher, version zero or contradictory ISA.

### DEX admission details

The private reader accepts one 035 image, at most 1 MiB. Maximum 512
strings of 256 UTF-16 units and 384 UTF-8 bytes each, 192 types, 128
prototypes, 64 instance fields, 192 methods, 16 concrete classes,
12 parameters, 32 registers and 1024 code units per method, 8192 total.
No executable debug information, annotations, catch handlers, static field
storage or class initializers. Methods use distinct ordered index deltas.
The profile consumes type lists and class data in canonical order.
Reference-only external framework types are resolved against a fixed
signature table. Never resolve a package-supplied framework class or an
unknown overload by name alone. Every code-bearing method needs a verified
instruction stream before the first allocation. Require that a constructor
initializes its receiver, reject use of a fresh object before construction,
and validate exact receiver and argument compatibility. A method or
result that requires an unimplemented word width is unavailable.
Bound live objects, call frames, dispatches and cumulative execution.

### Software CPU and native library profile

ELF records are read as bytes. Limit program headers to 16, loadable
regions to eight and the total mapped image to 256 KiB. Each load must
fit below 2 GiB in guest address space after the explicit shared-object
bias. Reject conflicting pages, fragments beyond the file, an executable
entry in zero fill and wraparound. The optional service stores code as
immutable interpreted bytes. It exposes no host address to a program.

A native Android leaf library is an ET_DYN object with no PT_INTERP or
unresolved dependency. Require bounded DT_STRTAB, DT_STRSZ, DT_SYMTAB,
DT_SYMENT, DT_SONAME and DT_HASH data. Limit a table to 128 entries, reject
unsupported relocations and imports, check unique function exports and a
fully file-backed executable symbol. Bind ABI to directory, requested
library to SONAME, and exported class, name and overload to the supported
JNI method. Pass JNIEnv and jclass as opaque simulation handles. The
supported numeric leaf can compute and return a value but has no syscall
access. Any unsupported instruction or attempted escape halts the invocation.

The software process has a nonexecutable stack ending at 0x7fff0000.
Pass a single program name, empty environment, page size, image entry
and valid program-header entries when mapped. Do not synthesize randomness
or an inherited file or environment value. Execution is bounded by call
and per-session instruction quotas. The CPU backend is replaceable if
it produces the same register effects, faults, system calls and outcomes.

### Static process profile

The initial automatic translation profile accepts a reachable, bounded
graph of integer moves, loads, stores, arithmetic, comparisons, direct
branches and constant-number system calls. Validate instruction starts,
both sides of branches and complete immediates. Refuse overlapping
instructions, branches into system-call pairs and invalid fall-through.
Lower register and memory operations into checked RAR operations. Map
each syscall site to a specific service operation. The interpreter can
execute a verified graph directly from immutable ELF bytes. A verified
device-control site uses direct execution in revision zero. It still has
only a private, virtual display. Unknown code, unsupported features or
budget exhaustion stop admission. No kernel or host syscall forwarding.

A session owns one initial process and at most one child at a time,
each with independent memory, descriptors and register state. Implement
clone with signal 17, zero stack override and no sharing flags. Return 0
to the child and its positive ID to the parent. Share open descriptions
and file positions, copy descriptor slots, and wake a blocked parent on
child exit. Support wait4 for the child or any child, optional WNOHANG,
optional status pointer and no rusage. Allow kill signal 0 or 9 for these
processes only. Exit closes descriptors and consumes the session when
the initial process leaves. No host PIDs, inherited buffers, processes,
signals, namespaces, shared host memory or scheduling authority.

The scoped terminal accepts bounded owner input, EOF and backpressure.
Private regular files have single-component names under the app's root.
Reject traversal, aliases, other directories and forbidden flags. Check
open mode and current authority at every operation. Make writes visible
to shared descriptions, enforce partial writes at capacity, zero-fill gaps
and flush at explicit sync, close or orderly termination. No executable
mappings. The sole optional graphics path is the synthetic /dev/fb0.
The FBIOGET_VSCREENINFO query reports 128 by 80 pixels of little-endian
XRGB8888. Writes modify a private surface. Never expose the native display
address or any other device. Linux negative errno is distinct from
interpreter faults and uncertain storage completion. All paths use the
same grant, output, execution and persistence limits.

### Activity linkage and dispatch

The current execution profile links one concrete public activity extending
the framework Activity. It may implement View.OnClickListener with a
public onClick(View) callback. No other user-defined base or interface.
Require an accessible zero-argument constructor and a protected or public
onCreate(Bundle). Override only known virtual callbacks. Reject unknown
overrides, shadowed framework packages, invocation-kind mismatches and
wrong signatures, including unused or off-path references. Private and
static helper code is bounded by the same register, call depth and fuel
rules. Lifecycle overrides must call the corresponding superclass exactly
once. Require the supported no-argument superclass constructor. Check for
initialization and proper runtime instance types before field access or
dispatch. Check method names and descriptors independently of indices.

Interpret the original code units or lower verified calls and immediate
results to RAR operations. A bounded per-launch object store has stable
reference identities and reclaims unreachable objects between callbacks.
Never expose a software address as an object. Keep activities, attached
children, listener and reference fields live. Null, dangling and wrong
class references cannot invoke another object. Revoke the whole launch
on an interpreter fault or interrupted dispatch. Discard late actions and
input while stopped. Each accepted input publishes a new view epoch.

The profile supports one selected library per ABI. Match its canonical
archive path, DT_SONAME, requested load and exported method. Use JNI name
escaping and the long name when overloaded, with no import search. User
code must call System.loadLibrary successfully before invoking a native
method. The library receives neither a pointer to the activity nor a
machine address. There is no second chance under a different ABI.

DEX can describe up to twelve parameters per prototype. The current
invocation subset is five single-word arguments including a receiver.
Reject wide values and dedicated narrow instance fields (byte, boolean,
char and short). Restrict overrides and superclass calls to the linked
public profile. A system-call number uses the low 32-bit selector on
both Linux ABIs. The Linux enrollment mask is strictly view, private
documents and child processes. Preserve the entire detached statement.
When opening a ZIP, every DEFLATE entry draws from the same 16384-block
allowance. Bound total input, output and blocks independently.
