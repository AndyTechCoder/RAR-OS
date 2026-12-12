# Packing List v0

Private study for [the optional runtime](runtime-isolation-v0.md) and
[second-party adaptation](adaptation-v0.md). The independent specification
role provided behavioral requirements before implementation on 2026-12-12.
The branch writer authors the application, CPU support, adapter and tests.
Neither role consulted Linux implementation code. No platform libraries,
startup objects or external application code.

## Question

Can a regular freestanding command-line program become an editable RAR
checklist without changing its ELF, applying any edit twice or granting
it additional authority? Test the same binary under interpretation and
under the RAR execution plan. Let that binary parse the commands, load the
list, validate labels and issue all file operations. A second-party adapter
maps its human interface to RAR components. Neither the renderer nor the
adapter may issue a file update on the program's behalf.

## Public behavior and dependencies

Use the [compiler ABI](compiler-abi-v0.md), System V gABI, AMD64 psABI
sections 3.2–3.4, AAELF64, AAPCS64 section 6 and the public Linux man-pages
for syscall, open, read, write, lseek, fsync, close, _exit and errno. Use
POSIX.1 open file description semantics and RFC 3629 for UTF-8. The
application format, commands and registration are specific to this RAR
test. It does not introduce a general protocol for desktop applications.

| Call | x86-64 | AArch64 |
| --- | --- | --- |
| openat | 257 | 56 |
| read | 0 | 63 |
| write | 1 | 64 |
| lseek | 8 | 62 |
| fsync | 74 | 82 |
| close | 3 | 57 |
| exit | 60 | 93 |

Use the existing ABI for register arguments, return values and clobbers.
Compile in the isolated build image. Reproduce both versions for both ISAs
and inspect the resulting headers, permissions, imports and relocations.
Keep the 16 KiB application file limit. Never execute these files on the
host or link them into the kernel. Only the optional software CPU consumes
the executable bytes.

An independent open starts at offset zero. Use AT_FDCWD (−100), the sole
relative name `packing.txt`, read-only (0) or read/write plus create (66)
with mode 0600. No truncate, directory traversal, device, child or network.
Bound checked guest pointers. Advance by actual bytes transferred. A
failed seek must leave the offset unchanged. Support seek from beginning,
current position and end in the regular file, signed offsets and bounded
zero-filled gaps. Seeking alone cannot extend the file. A terminal seek
returns ESPIPE. Keep EOF distinct from waiting and raw errors. Reject
zero progress on write. Never retry close or an uncertain operation.

## Application state

A missing file means three unchecked items, Passport, Charger and Water.
Version 2 substitutes Bottle for Water **only on first use**. An existing
file always wins. Viewing or quitting a fresh list leaves the file absent.
Other open failures and a damaged file cannot initialize or replace data.

Exactly 125 bytes form a canonical file.

* The eight bytes `Packing` followed by LF start the file.
* Three rows follow in order. Each has its one-byte decimal index 1–3,
  space, `[ ]` or `[x]`, space, a 32-byte label field padded on the right
  with ASCII spaces, then LF. Each row occupies 39 bytes.
* Require 1–32 UTF-8 bytes before padding. Preserve exact bytes, including
  combining marks and interior spaces. No leading or trailing Unicode
  White_Space, C0/C1 controls, DEL, U+061C, U+200E–200F, U+2028–202E,
  U+2066–2069 or U+FEFF. Surrogate encodings, overlong sequences and
  non-scalars are invalid. No truncation or automatic normalization.
* Require the entire file, including fixed widths and the final LF. Reject
  empty files, trailing data, absent rows, reordered rows and unknown
  markers. A shortened name fully replaces any prior suffix.

## Observable terminal

On startup and after each completed command except quit, write the full
canonical file representation to stdout, followed by the following ASCII
bytes with one LF where shown, then a greater-than sign and one space.

```text
toggle N  name N TEXT  show  quit
>
```

Commands are case-sensitive. One LF terminates a command. Accept exactly
`toggle N`, `name N TEXT`, `show` and `quit`. N is one of 1, 2 and 3.
The remainder of a rename after the single delimiter is its label. No
other spelling or extra tokens on fixed commands. A rename to the same
bytes is a no-op. Invalid input, including an overlong line, writes
`Invalid command` and LF on stderr, keeps the list and prompts again.
Consume an overlong line through its first LF without executing a prefix.
EOF at the prompt and quit finish with status 0 and no additional output.
Incomplete input at EOF is discarded with the invalid-command diagnostic
and status 2. File read failure writes `Cannot read list` and LF and
exits 3. A save failure known to the program writes `Cannot save list`
and LF and exits 4. An input or output fault may terminate immediately
with status 5. ABI and broker failures can terminate outside the program.
No failure authorizes another dispatch.

## Consent, publication and rendering

Bind both routes to the measured RARELF00 release for
`org.example.packing`, issuing certificate, exact source digest,
generation, ISA, declared VIEW and DOCUMENT and this adapter version.
The program needs private file access. Without that grant it has no
private snapshot, and cannot show any previously saved name. The same
file and principal follow the approved upgrade. Do not supply access to
Notes, other programs, the desktop, an account ID or the network.

The trusted shell authorizes at most one complete change to a specific
row per explicit command. Check its old revision, byte-exact resulting
file, all other records and the new durable receipt independently. Allow
only that command's publication. Creating the file must not be a second
durable write. Partial writes, dirty close or exit after failure, a forged
receipt and a second confirmation cannot expose partial state. Require
authenticated reopen after an unknown outcome. Do not claim success from
stdout alone. This is a RAR storage guarantee for this registration.

Only the exact enrolled revision on an adapted route can convert the
listing to native controls. Interpret at a completed input boundary,
independent of read and write splits. Keep stderr separate. Never execute
a label, markup, escape sequence or terminal output. Compare with the
authorized snapshot before exposing actions. Refuse incomplete or
unexpected output. A different program with identical text has only inert
terminal output. Freeze selection before execution. Direct mode keeps
the terminal and all of the same broker checks.

Expose three stable, accessible checkbox and rename actions. A check
sends one toggle line. Editing, selection, closing the keyboard, Back,
changing display and cancelling an edit send nothing. Reflow preserves an
unsent draft and its selection. Save sends exactly one validated line.
Protect unsent input on dismissal, account change and upgrade. Recheck
invocation, epoch, focus, authorization and screen at every activation.

## Acceptance

Use the same starting state and commands for direct and adapted comparison.
Check stdin, stdout, stderr, charges within one ISA, committed bytes,
authorized revision, exit and cold reopening. Exercise both application
ISAs on both boards, compact and docked. Include stale input, denial,
cancellation, split UTF-8, malformed labels and files, short transfers,
wrong release, rollback, precommit failure, lost acknowledgement and a
spoofed presentation. Keep precise limits, sample sizes and performance
measurements with the branch evidence.

## Current interaction contract

In Apps, choose Browse, then Packing list. On compact displays the short
tile label is Pack. The consent sheet can disable private storage or
choose the original terminal. Without storage the program exits 3 and
only an error appears. Both routes run the same signed command processor.

* In the adapted view, tap a row to check it. The pencil opens its separate
  rename field and selects the previous label. A touch also opens text
  entry. On a wider screen the pencil has a Rename caption. The field and
  Save button are separate targets. Use Tab or Shift-Tab to cycle across
  all six row actions or the three editor controls. Arrows navigate the
  rows and their actions. Enter activates the focused control. Enter in
  the field tries to save. With no focus Enter only reveals focus.
* Invalid or oversize input cannot send a partial command. Cancelling a
  rename, hiding the keyboard, pausing and changing the display commit
  nothing. Keep the draft and selection through resize. Creating a draft
  disables upgrade and protects even an empty draft on dismissal. Leaving
  through the explicit End access action retires the whole session.
* A direct terminal accepts a single line at a time. It shows separate
  standard output and error. At a completed prompt the last response
  replaces the preceding response. It never grows an unbounded history.
  Drag down over output or press Page Up to read earlier lines of the
  current response. Drag up or press Page Down to return to its end.
  A thumb appears only if more lines are available. Resizing clamps the
  distance from the end. Submitting a line, draining output or sending
  EOF follows new output. Scrolling cannot edit, invoke or send a line.
  Ignore right padding when wrapping. Preserve embedded spaces and line
  breaks. This affects only paint, never the program bytes or transcript.

The replaceable painter in services/adaptive/checklist.rs receives three
validated values, focus, a draft and a save-enabled flag. Geometry drives
the painter and pointer hit tests. Spacing, icon, summary and progress can
change without affecting the file, registration, executable or grant.
The shell binds those controls to user actions in packing_ui.rs. Retained
rendering tracks focus and caret offsets. Only the foreground monitor
owns a checked application response.
