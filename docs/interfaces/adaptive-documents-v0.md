# Adaptive workspace and private volumes • v0

Only for synthetic workspace data in the experimental cloud lab. No existing
M4/M5 disk or key is an input. An owner is a trusted service binding, never
a pathname or an app-provided integer. The native shell's Files, Notes and
Terminal share one workspace. Untrusted compatibility programs have no implicit
access to it. Do not mount unknown or damaged media as empty. A new volume
requires a specific initialization request on a fresh lab disk.

## Tree

A little-endian byte string starts with RARTREE0, the next unique u32 ID and
u32 record count. ID zero names the implicit root directory. Up to 128 records
in strictly increasing ID order follow. Each has u32 ID, parent ID, revision,
payload size, one byte of flags (bit 0 directory, bit 1 in trash), one byte
of name size and a 62-byte UTF-8 name field padded with zeros. Payload follows
immediately. Directories have no payload. File bodies are limited to 256 KiB
and the entire encoding to 1 MiB. No control characters, empty names, slashes,
backslashes, whitespace at either end, dot paths, directional overrides or
duplicate live sibling names. Comparison is byte exact. IDs never recur.
Opening a reader verifies lengths, all parent chains and sibling constraints.

Files and directories use the same atomic move and rename operation. Directory
moves must preserve acyclicity. Trashing an ancestor hides its subtree without
discarding descendants. Restore needs a live parent and a free name. Purge is
an explicit, separate action for an individually trashed leaf. A stale writer
must present the expected file revision or fail without changing content.
Capacity and revision exhaustion preserve the prior state. The writer owns
exclusive access until the snapshot is committed. A migration would require a
new identifier, a separate destination, verified readback and preserved rollback.

## Commit protocol

An 8 MiB disposable virtual block device provides 16384 sectors of 512 bytes.
It has two independent banks at sector 0 and 8192. Only initialize explicitly
provisioned blank media. Never interpret absence of a good header as authority
to initialize. The key and unique write identifier come from the trusted owner
of the workspace. In the lab both are public test inputs. A production key
manager, rollback counters and secure randomness are outside this format.

A bank starts with one header. Bytes 0–7 are RARVOL00, 8–15 the positive
little-endian generation (odd bank 0, even bank 1), 16–23 a nonzero write ID,
24–27 the size of the tree, 28–31 reserved zero, 32–63 the SHA-256 of the
tree. Bytes 64–79 are a ChaCha20-Poly1305 tag over the 64-byte header as
associated data with an empty body. Remaining bytes are zero. Nonces concatenate
the 8-byte write ID and little-endian u32 sector index within the bank, zero
for the header. Each subsequent sector authenticates the same associated data
and holds 496 encrypted bytes followed by a 16-byte tag. Require canonical zero
padding. Never reuse a write ID under the same key, even following failed IO.

Validate the tree before installing it. Invalidate the inactive header and
flush, then write the encrypted sectors and flush, then commit the header,
flush and read back. An error after starting the transaction freezes writes
until remount. A reader verifies both bank identities and the newest complete
tree. Corruption leaves the previous intact snapshot available read-only, or
an explicit error if neither survives. No merge or automatic repair. Old
plaintext does not enter other owners' workspaces. Migration requires an
independent signed reader and write to another volume.

A single surviving bank, even with an all-zero peer header, mounts read-only.
An empty bank cannot distinguish an interrupted write from rollback. A new
volume commits its first two revisions in one writer session. Durable rollback
protection against replacement of both banks requires an independent counter.

The root reserves the name `.preferences` for exactly one optional four-byte
file. This record never appears in path resolution, public item reads or
directory listings. Only the settings service can create or mutate it. The
first byte selects version 1. Theme 0–2 is followed by flags for large text,
reduced motion and covers, then one reserved zero byte. Unknown settings
versions and reserved bits are rejected. The editor uses a separate UTF-8
buffer with a byte-offset selection and scroll anchor. Save after 750 ms
of inactivity or five seconds of continuous edits. Updates use the loaded
revision and stay marked unsaved through a failed write or failed flush.

## Nonblocking ARM queue completion

A disk call may return RETRY with a submitted descriptor outstanding. The
only permitted continuation is the same operation and sector from the sole
disk principal. The poll path cannot submit another descriptor, consume a
changed source page, or transfer ownership of a destination until a valid
completion. The caller yields before polling again. Set a half-second bound
on the ARM physical counter, with an independent attempt cap. Unexpected
operations, reset, invalid completions and timeouts retire the queue without
reclaiming the DMA pages. A timed-out save has an unknown outcome. Keep
the draft, block implicit retry, and do not acknowledge a successful close.
Report only a fixed failure class. No sector contents or key material.

## Optional application profile

The private application image may coexist with a document workspace on
the same disposable virtual disk. Keep sector 0 and 8192 as the document
headers. Limit each document bank to its first 4096 sectors, including
the header. The maximum tree needs 2115 sectors of ciphertext and one
header. The application volume uses the same limit, with an additional
4096-sector offset for each bank. Reject out-of-bank operations before
computing physical addresses. The two volumes use separate keys. Continue
using the document test key, SHA-256 of the 32 public fixture bytes.
Derive the application test key as SHA-256 of the ASCII domain RARAPPS0
and the document key in that order. The synthetic data is not confidential
from the lab operator.

The single disk service admits just the trusted shell. Provision both
blank pairs explicitly, commit two valid initial snapshots per volume,
then accept separate requests. Mount both volumes before continuing a
session. Require two healthy generations in each and increasing transaction
IDs. The next write uses the highest authenticated transaction ID plus
one in its own volume. Check for exhaustion. A failure stops writes to
both until a fresh checked mount. Never format a failed mount, copy a
record between stores, expose the app volume in Files, or expose a disk
sector or exchange page to an optional worker. A native-only reader still
sees only the document headers. The two volumes commit independently.
There is no cross-volume operation with an atomicity promise.

When two bank headers authenticate, check the older bank's payload and
tree as well as the current bank before authorizing writes. A failed I/O
operation is an error, even on the older bank. Authenticated metadata
with corrupt older contents permits read-only recovery of an intact
newer tree. The dual-volume session requires both writable mounts.

At most one save can own the exchange page. A full, timely reply for the
outstanding length releases ownership. A send failure, timeout, refusal
or unexpected length leaves the gate closed for both stores for the
remainder of that boot. The client cannot overwrite the exchange and
attribute an old reply to a second snapshot of the same length. A failed
native save keeps the draft open. A background failure retires optional
content and invalidates its presentation sequence before exposing the
native storage error. Closing a session with a failed save is refused.

## Isolated interruption check

The experimental recovery build alone adds a fixed fault around the
user-mode block service. There is no fault-control syscall, external
sector selection, extra disk or diagnostic write command. The trust
boundary and firmware profiles stay unchanged. The lab uses two distinct
boot challenges. Its assigned empty synthetic disk and volume seed alone
survive the transition. This check is separate from ordinary provisioning
and from reopening a healthy volume.

- Publish generations 1 and 2 on the real virtual controller. Include the
  first challenge in the second saved note.
- On the third commit, flush the cleared header for bank zero, write
  the first encrypted data sector and flush the prefix. Return a
  synthetic error on the next data sector. Verify this exact path and
  an uncertain receipt. Freeze writes and leave an editable, visibly
  unsaved draft. No repeat write can reach the medium.
- In a new guest require read-only recovery of generation 2. Verify the
  challenge and document version, reject another edit and an attempted
  commit, and present the saved state with its read-only status. Verify
  equal whole-disk digests before and after that boot. Never continue a
  transaction counter from the recovered generation.

Read-only is enforced at the volume and workspace. The underlying virtual
device remains the same. This is a deterministic interruption experiment.
It cannot establish real power-loss or hardware flush guarantees.

## Native editor history and local copy

Every insertion, cut or replacement must be undoable when accepted.
Keep up to 24 complete interactions in a 12 KiB byte log. Charge both
removed and inserted bytes. Evict only whole oldest edits when space
runs out. Refuse an operation larger than the whole budget before any
mutation, retaining text, selection and both history directions. When
branching after undo, discard the redo tail. A successful save retains
the history. Opening another note clears it.

The native Notes editor can hold one private selection of up to 4 KiB.
A cut must fit in full, require a writable current note and store the
selection exactly once. Copy cannot erase text. Paste requires the same
active note and revision checks as typing. It replaces the selection
atomically and never truncates a UTF-8 sequence. Clear the private copy
when the document, native app, active profile or surface changes. It
is not a keyboard, file, session or cross-app service. Do not persist,
expose or log the buffer. This draft provides no global clipboard.

For the native-only continuation of an existing lab disk, use private
command 9. Authenticate both document generations at the normal bank
offsets. Enforce the same first-half bank ceiling as the optional image.
Return exactly the verified tree, then accept ordinary SAVE and STOP.
Use checked successors to the mounted transaction counter. Never reset
it on a reattach, even if the mount follows a native-only boot. The
standard read-only reopen commands remain read-only.
