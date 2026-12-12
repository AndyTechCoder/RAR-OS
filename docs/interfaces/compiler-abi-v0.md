# Freestanding console tool interoperability

This private extension to [Universal application formats](universal-formats-v0.md)
defines an acceptance target. Keep [runtime isolation](runtime-isolation-v0.md)
and [the adaptation boundary](adaptation-v0.md). The read-only specification
role supplied the behavioral requirements on 2026-12-12 before implementation.
The branch writer creates original test programs and implements only the
observable subset. No platform source, platform libraries or imported loader.

## Sources of behavior

* System V gABI sections on the ELF header, program headers and program loading.
* System V AMD64 psABI sections 3.2–3.4 including process initialization.
* AAELF64, AAPCS64 section 6, Arm Architecture Reference Manual for
  A-profile architecture, A64 instruction descriptions.
* Intel 64 and IA-32 Software Developer's Manual volume 2.
* The public Linux man-pages interface descriptions for elf(5), execve(2),
  getauxval(3), syscall(2), read(2), write(2) and _exit(2).

## Provenance and application

Produce a small console program that reads a line and computes a wrapping
32-bit FNV-1a checksum. Count bytes before LF. Exercise initialized static
data, stack storage, zero-fill and both output descriptors. Specify input,
EOF, oversize and failure behavior in its source and oracle. Compare a
second build with different behavior after changing a source operand.
Use independent host arithmetic and fixed and fresh inputs. Never execute
foreign binaries in the host or through the firmware.

Use the pinned offline Rust compiler in freestanding mode, with the
RAR-owned entry and syscall veneer as the only low-level dependencies.
Retain the original optimized compiler output with no patching. Require
identical artifacts from two clean builds per CPU. Record image, compiler,
linker, source digests, target flags, license and checksums. Check headers,
dependencies and symbols independently before signing the bytes under
the test enrollment. No CRT, libc, platform startup or unresolved imports.
Identify bare-metal target results as freestanding Linux ABI examples.

## Admission

Use the existing detached RARELF00 enrollment with VIEW only. Require
the signed ISA and digest to match. Interpret little-endian ELF64 ET_EXEC,
System V or Linux OS ABI. Accept stripped programs. Use at most 16
program headers and eight PT_LOADs, and at most 256 KiB in mapped image
below 2 GiB. The stricter board limits are 16 KiB of input and 160 KiB of
address space per process. Preserve the existing quotas.

Require checked table spans, segment arithmetic, file size no larger
than memory size, ascending disjoint loads, zero, one or power-of-two
alignment, and congruent file and virtual offsets modulo both alignment
and page size 4096. Map R, RX and RW separately, including zero-filled
tails and pure BSS. Reject W+X, page aliases, executable stacks, stack
collisions, interpreter, dynamic dependencies, TLS and unresolved
relocations. Entry must lie in file-backed executable code. Accept only
checked inert metadata, non-executable GNU stack and accurate resident
PT_PHDR before the first PT_LOAD. Never rely on sections, symbols, fixed offsets or the entry being
the first byte of a segment.

## Process entry and execution

Start below 0x7fff0000 on a non-executable 16-byte aligned stack. Use
64-bit argc of one, argv[0] pointing to a local NUL-terminated name,
null argv and environment terminators, AT_PAGESZ of 4096, AT_ENTRY and
AT_NULL. Include AT_PHDR, AT_PHENT and AT_PHNUM together only if the
actual header table is resident. Do not forward host environment or
invent randomness. The x86 function entry convention has RSP+8 aligned
to 16 and a checked 128-byte red zone. On Arm require aligned SP for
stack accesses and calls. BL sets X30. Check target and continuation
for each direct call, bound nesting to 16, and require exact paired
returns. Reject indirect branches outside the proven graph.

Inventory every supported integer form. Check signed and unsigned
conditions, carry and borrow, branch bases, shift counts, width and
subregister behavior, SP and zero registers, wrapping register arithmetic,
checked addressing, read-only data and stack guards. Charge original
instructions, including fused groups and failures. Reject invalid
fall-through, truncated or overlapping instructions, interior targets,
unsupported SIMD and floating point, reserved forms and system operations
outside the profile.

Prove a constant syscall selector at every gateway. For x86 use EAX with
arguments RDI, RSI, RDX, R10, R8, R9, return in RAX and clobber RCX and
R11. For Arm use SVC 0 with W8, arguments X0–X5 and return in X0. The
read, write and exit numbers are 0, 1, 60 and 63, 64, 93 respectively.
The tool needs only these three calls. Never broaden its authority on
a fault. Exercise short transfers, blocked resume exactly once, fragmented
input, EOF, negative errors, bad guest addresses, denial, ordinary status
and exhaustion. Require exact output and error streams, exit or fault,
effects and unmodified source in both execution paths and both boards.
Compare instruction counts within one ISA.

## Implemented integer profile

The static graph follows reachable file-backed code only. There are
at most 1024 operations. A direct-target call enqueues both its target
and continuation. Each task has an independent stack of 16 expected
continuations and entry stack pointers, outside its writable address
space. Check the SP range and 16-byte alignment at each call. Before a
return, require the recorded SP and exact destination in X30 or on the
AMD64 software stack. Reject a return with no caller. The static profile
has no register-indirect jumps, function pointers, callbacks into host
code, exception unwinding, floating point or vector operations.

* **AMD64.** One optional REX prefix. Byte, dword and qword register
  and memory MOV, MOVZX from byte, MOVABS, LEA, ADD, OR, AND, SUB, XOR,
  CMP, register and group-zero immediate TEST, NEG, INC and DEC,
  immediate and two-operand IMUL, SETcc, CMOVcc, SHL, SHR and SAR
  with immediate, one or CL counts on dword and qword operands. A CMOV
  checks its source even on a false condition and a dword destination
  clears its upper half. Byte immediates preserve adjacent bits. Address
  forms include signed displacement, REX-extended base and scaled index,
  and RIP-relative addressing. Legacy high byte registers are excluded.
  Allow register PUSH and POP, direct relative CALL, RET, JMP and short
  and near Jcc. A service gate is MOV EAX or RAX with an immediate
  selector followed by SYSCALL. Preserve the low-width parts of the
  destination as required and clear upper bits for dword register writes.
* **A64.** W and X wide moves, ADD and SUB including flag-setting
  comparisons with immediate or unshifted registers, logical register
  operations with immediate shifts and optional inversion, logical
  bitmask immediates, SBFM and UBFM extracts and shifts, BFM insertion,
  integer MADD and MSUB, UMADDL and UMSUBL with two unsigned W factors
  and an X accumulator, conditional select, increment, inversion and negation,
  conditional compare against a register or immediate, ADR, ADRP and
  NOP. Load or store 1, 2, 4 or 8 bytes with scaled unsigned offset,
  unscaled offset, pre-index, post-index or extended register offset.
  Allow signed byte and halfword loads to W or X and signed word loads
  to X. Register arithmetic names the zero register at index 31. Immediate
  arithmetic may address SP. LDP/STP use two 4- or 8-byte values. Validate SP alignment and
  writeback overlaps. Branches are B, BL, B.cond, CBZ, CBNZ, TBZ,
  TBNZ and RET X30. A service gate is a constant MOVZ or MOVN into W8
  or X8 followed by SVC 0. SP and the zero register are distinct.
* **Both.** Some mnemonic variants and operand combinations remain
  outside this subset. Only complete decoded operations can be branch
  targets. A service gate costs two original instructions. A stack
  guard failure costs one. Check a small PC lookup against the complete
  address and fall back to binary search for collisions. A hit is
  never a grant. Direct execution decodes the original immutable
  instructions and confirms the exact number at each service gate.
  Adaptation evaluates the typed plan. Both use the same checked
  address space and grant boundary. The simpler JNI leaf profile
  remains separate and cannot issue a process service request.
