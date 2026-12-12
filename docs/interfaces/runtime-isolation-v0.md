# Optional application profile v0

Development branch proposal under [ADR 0043](../proposals/0043-optional-runtime.md).
Owner is the application runtime workstream. The host and board lab retain
their [existing limits](../../tools/rar-lab/adaptive/README.md). Public
native app contracts remain unchanged.

## Composition

Build two different RAR userspace images for the selected CPU. One provides
the native workspace. A separate RAR program contains the optional format
readers, execution engines and adaptation service. It has its own static
ELF header, page plan, entry and return-PC validation. The native-only
build excludes both this image and its role. No native program links to
foreign ABI implementations. Neither configuration runs an external
loader or parses foreign formats in supervisor mode.

In the application profile reserve a fifth 8 MiB arena. The additional
task has the same [private mappings](adaptive-runtime-v0.md) and trap rules,
without disk, display, tty, NIC, network scratch, sector or storage
exchange access. Task 0 and task 4 have one additional directed pair of
four-word channels. No other role can send or receive on them. Exit or
fault cancels the channels and prevents use by a future claimant. No slot
reuse within one boot. An inactive worker parks. Untrusted programs run
under a finite interpreter budget. A hardware timer independently preempts
the worker.

The single extra data region in the application profile is at 0x1800000.
It uses at most 1 MiB of the optional task arena beginning at offset
0x640000. Only tasks 0 and 4 have RW/NX mappings. Never place executable
bytes there for native dispatch. Copy messages to private memory and check
the complete frame before using any field. No host addresses, credentials,
keys or executable authority in messages. The shell selects an approved
catalog entry, owner, input and grant set. Interpret calls as requests,
bound to one current owner and invocation. Validate size, generation,
operation, expected state revision and caller on both sides. Discard
late results and erase shared data when disposing a session.

## Trust and failure

The optional service is a signed-image trust domain for interpreting
untrusted bytes. Independently authenticated programs are isolated by
private, bounds-checked software address spaces inside it. They do not
become native tasks. A trap, malformed object, exhausted instruction
limit, address failure, unimplemented call or permission refusal cannot
grant authority or restart the same action under another principal.
The shell can close the optional session while continuing its own work.
Keep an unconfirmed write in an uncertain state until a fresh mount.
Do not allow a replacement process to inherit callable references,
unspent commands or active service leases.

Firmware, lab boot, workspace, transfer and application fixtures use fresh
disposable machines. Removing the optional service must leave normal
native builds, display, storage and recovery behavior intact. The
synthetic install path accepts no credential or host pathname. Test
the independent channels, permission failures, budget exhaustion, fault
recovery, idle behavior and native-only operation on each board.

## Selected task and memory layout

The branch-only compiler flag rar_compat selects five slots. Four slots
retain the same native workspace image. Slot 4 loads a separate RAR ELF
from the pinned builder. Validate each image independently and use the
chosen image for both copying and trap return. Only a file-backed address
in that slot's executable segment is a valid saved program counter.
No user image can supply either path. The native-only build accepts no
runtime image and has no slot 4. Its allocator and authority remain fixed.

Map exactly 65536 bytes of the proposed exchange at 0x1800000,
starting at offset 0x640000 in slot 4. It ends before that slot's unused
sector page. All user mappings are private except the separately approved
directed regions. Both endpoints see normal read-write, non-executable
data. No other task can address it. Zero the region before scheduling,
remove x86 bootstrap aliases and erase both endpoints' shared bytes with
volatile writes before switching off either retired root. The processor
is single-core. Interrupts are masked during retirement. The ARM pool
ends at 0x43800000, below pixels and DMA. The optional x86 arena is
11264 pages including foundation data.

The optional isolation test intentionally reads the absent native storage
exchange from slot 4 at the end of a session. Only a user read translation
fault on that exact address reports the expected isolation event. Other
faults retain their original error behavior. Require release of mailboxes,
wiped shared data, a responsive native shell and no repeatable activation.

Reject an executable mapping that would include an entirely unbacked
page. Only the last, partly file-backed page may include padding.
Preflight saved PC, stack and platform-specific frame conditions before
applying any system call. A rejected frame cannot cause I/O. Timer
acknowledgement and fault reporting still run before retirement.

## Optional channel v0

One alternating conversation starts after the independent 32-bit
preemption challenge. A mailbox word is the exact number of meaningful
bytes, 21 to 65536. Copy aligned words into private memory, clear the
shared words and check zero tail padding before decoding. No Rust view
borrows shared storage. The header contains eight bytes RARIPC00, a
positive u64 turn, the same total length as u32, then an operation byte.
The shell sends turn one. Increment on every send or receive, including
refusals. No wrap, skipped turns, extra fields or duplicate responses.
Integers are little endian. Byte arrays and UTF-8 use a u16 length unless
fixed by the operation. Canonical booleans are zero or one. Enum numbers
and field order follow the independent SDK codecs in sdk/compat/protocol.rs.
There are no pointers or serialized native structs.

- Shell to service. Select an installed index, CPU and preference. On a
  strictly increasing view epoch, send one event, lifecycle operation,
  terminal input, owner retirement or resize for the current invocation.
  Only at the idle boundary may the lab request the isolation probe.
- Service to shell. Open a release, check authority, publish private state,
  request a fix, post a notification or close. The corresponding response
  is one lease, acknowledgement, revision, position or rejection. An
  invalid reply terminates the conversation. Transport failure on a commit
  is ambiguous. Discarding the service never authorizes a retry.
- View messages carry a validated control tree or bounded terminal data
  including up to 2048 stdout bytes, 1024 stderr bytes and one optional
  128 by 80 XRGB frame. Hidden states report only their identity and
  phase. Recheck foreground and release route at presentation. Only a
  successful lease observation can update the screen. Treat recorded
  instruction, operation and peak usage counters as diagnostic.
- After close the service reports completion. The shell can explicitly
  quiesce an activity at a completed view for a selected update, suppress
  retirement of its grant record while the old execution is discarded,
  then permit only the new verified open. Any interrupted transition
  retires the old actor. No grant is cached in a worker.
- Endpoints park when idle. Timeouts, malformed frames, missing peers and
  oversize operations fail closed. A failed channel never re-synchronizes
  with another invocation. Data words are zeroed again on kernel teardown.

The guest catalog carries fixed signed inputs only. The current tighter
board limits are 16 KiB per source, 1 KiB per detached statement or
publisher, 16 KiB each for DEX and extraction, and 160 KiB per software
address space with at most two spaces. Reject before copying an oversize
container and before opening a lease on oversize contents. The larger
independent format ceilings are applicable to host tests. Executable,
static and stack usage must fit the existing private mappings.

## Development measurements

Only in the optional profile the shell can request the largest observed
user stack depth for itself or the worker, with register call 16, slot 0
or 4 and a zero second argument. Sample only a valid saved user SP on
entry to the supervisor. Return a byte count relative to the fixed stack
top, never the contents, a program counter, or a pointer. Retain the peak
through retirement within this boot. No application, storage or link
task can read these counters. The samples are lower bounds, not a proof
of the maximum stack depth between traps. The page guards still enforce
the full limit.

The lab also records actual ELF segment sizes and fixed reservations.
An allocation-free task has no general heap. Report its image and stack
limits separately from high-water software counters and from physical
memory allocated by the virtual machine. Measure user actions including
synchronous IPC, commit when applicable, layout and scanout in 100 Hz
guest ticks. Use controller wall time separately. Do not treat simulation
rates as device results.

## Activity result diagnostics for the optional service

The installed table appends entries 15, 16 and 17 for Waypoints releases
1, 2 and 3. Require the registered issuer, source digest, origin, CPU,
identity and version at every open. Continue to compare the caller's
grant with the live broker before exposing a frame.

Reserve operation 22 for a foreground control view with two-activity
diagnostics. All earlier encodings, including operation 15 for other
activities, retain their previous format. Operation 22 carries the
ordinary usage counters, a u64 callback history for this dispatch, a
u32 completed result count, a u8 state and, if the state is nonzero,
a u16 request code. The ordinary control tree follows. States 0, 1,
2 and 3 indicate no result, awaiting a child, cancelled this dispatch
and successful this dispatch. A code can be zero. At most 8192 results
can be delivered. A completed event must include exactly one result
callback and have a positive count. Other states have none.

Pack up to eight lifecycle entries in the low 40 bits, shifting left
five before appending each one. Codes 1 through 9 indicate create,
start, resume, pause, stop, destroy, restart, back and result. Add 16
for a private child, which cannot receive a result. Zero padding
belongs only above the oldest entry. A dispatch with no callbacks
has value zero. Reject noncanonical codes or unknown states. Only the
new multi-activity releases use this variant. Hidden frames continue
to carry identity and phase only. These fields are diagnostic and give
no service access. Never include an intent, extra, object handle or
activity-private data in this record.

## Orientation and compiled layout

For the [compiled resource subset](compiled-resources-v0.md) the shell
derives a single orientation from the trusted logical display. Landscape
means width strictly greater than height. All other shapes use the
default layout. Both selections use the same issuer, rights and grant.
Never accept a worker-supplied device identity or let the worker request
a mode switch.

| Purpose | Default | Landscape |
| --- | ---: | ---: |
| Start or start after upgrade, top-level operation | 1 | 23 |
| Resize command | 8 | 15 |
| Resume command | 11 | 16 |

The rest of each encoding is unchanged. Resizing a foreground activity
produces a fresh epoch without consuming an input or replaying a callback.
A suspended activity receives the current orientation when resumed. Keep
the current view private until the resumed or resized reply passes the
usual checks. A console can accept either orientation without receiving
device details. The shared source and the signed release stay immutable.

For each control the low 14 bits of the existing little-endian size word
hold the validated font size from 1 through 512. Bit 14 requests content
width. Bit 15 requests parent height. Both clear means parent width and
content height, preserving every earlier control. The original path fits
content width to measured text or hint and padding, bounded by the available
column. Parent height requests at least one viewport. The adaptive path
maps controls onto RAR spacing and typography. Both routes preserve the
tree, visible text, minimum input target, scroll access and tab order.

Control role 6 represents a busy indicator. Value and maximum must be
zero. The shell shows an unfilled segment of a ring without announcing
a numeric fraction. Role 5 remains a determinate progress control.

Installed indices 18 and 19 designate the two signed releases of Postcard.
Use the same multi-activity diagnostics as Waypoints. Bind only the Home
save action to the sole text key named body in that activity's private
preference record. The preview has no write authority. Reflow, returning
a result and cancelling a preview do not make the draft durable.

## One outgoing plain text offer

Follow [the text handoff contract](text-share-v0.md). Private reply tag 24
is a single-activity foreground view, with the same statistics and tree
as tag 15 followed by one length-prefixed UTF-8 string. Use the ordinary
array encoding, with a minimum of one byte and a maximum of 256. No
target identifier, HTML flag, grant, source name, trusted title, URI,
application reference or result callback crosses the channel. Reject
trailing bytes and attempts to combine this tag with a result timeline.

Catalog index 20 designates Pocket card version 2. Version 1 at index 3
keeps its original bytes. Both releases retain the same identity, signer
and maximum rights. A chooser offer must exactly match the stored card
visible on the saved page of version 2. Bind its Share control to the
published invocation and epoch. Accept no commit or other side effect
during the offer. No other response can open this picker. Stop the sender
before showing the destination. Consume each confirmation once and check
the stopped lease and process again before creating a document. Re-entry
delivers an ordinary Resume command with the current orientation.

## Withdrawing a private document

A worker that received private files may keep them in memory. When an
external request withdraws an active DOCUMENT grant, retire the actor and
its outstanding approval immediately, even while the application is paused.
Display checks must fail before the next shell tick. That tick discards
the old worker context without delivering application callbacks. Require
a fresh review to open another invocation. A view-only invocation receives
no files. The application's normal initial denial behavior still applies.

For a registered document format, the trusted shell uses the catalog's
checked open path. Validate the whole private snapshot against the
registered schema before publishing an install or upgrade. Recheck expiry
after validation. On a view-only opening the private check is temporary.
Only a second monitor built from an empty snapshot may persist. A format
error produces a negative opening response with no lease and the worker
can accept another request. The generic storage bridge accepts opaque
snapshots and supplies no application schema. It is unsuitable as a
direct shell launcher.
