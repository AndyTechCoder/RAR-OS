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
