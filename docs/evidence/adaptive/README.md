# Branch validation ledger

The [scope](../../tasks/adaptive-m6-m9.md) defines acceptance. No release or
physical-device claim. Each JSON file records an observation at an exact source
and controller. Later revisions must demonstrate retained behavior again.

[Guest screen gallery and pixel checks](screens/README.md)

## ARM64 and x86 boot

[Boot transcripts and hashes](boot.json) at dcbe2b1198387cc7e121e6c8b7ff4d5f37b82ae5.
The independent read-only reviewer checked the fixed controller and successive
changes through this commit before guest execution. Controller file SHA-256
59300bc93cc1a118387451932f794f2525eeaf565db4ba6068c6fce62b86bde9.
Use the [external bootstrap](../../../tools/rar-lab/adaptive/README.md) with
that pin for controller and source, architecture arm64 then x86_64 and
scenario boot. Recheck both run directories with
`python3 -I -B tools/rar-lab/adaptive/verify.py <arm-dir> <x86-dir>`.

Both builds per machine matched byte for byte. One guard fault occurred
before the shell read the fresh challenge. Both workers had to observe an
interrupt and return different transformations of that input through kernel
mailboxes. Readiness from emulator launch took 223 ms on ARM64 and 3854 ms
on x86 including OVMF. Single observations with different firmware paths
cannot establish relative speed or a production latency budget.

At 50e7bfc the x86 boot test stopped before firmware because QEMU requested a
temporary image in read-only /var/tmp. The reviewed dcbe2b1 launcher instead
copies to disposable /tmp. No exposure of host storage or writable root.
Full transient compiler logs, boot bytes, serial and runner metadata remain
in the disposable cloud workspace. The committed records contain the
verified summaries. They are separate from release archives.

## Host regression checks

The network-disabled pinned Rust 1.95 image ran four adaptive loader/scheduler
tests, 26 crypto tests, 16 Expansion tests and 115 Modern service tests.
The new adaptive services suite also exercises directory graph validation,
1,000 deterministic edits, stale writes, wrong keys, damaged sectors, and
every write prefix of a multi-sector update with flush failures. These test
Rust logic with a memory-backed device. They do not prove guest disk behavior.

## Block devices and fresh mounts

[Persistence transcripts](persistence.json) at bec49aed997d96b16f673282b88d7e760521f536
with that reviewed controller (SHA-256
496ef761363af01bbe2ee906fb949838bd02396265518462a0dfd7d65db7474b).
The launcher started two separate emulator processes on each board, using
the same temporary disk within each pair. A role with no framebuffer or
console access committed two revisions through the primary synthetic ATA
master on x86 or MMIO virtio block on ARM. With a fresh handshake, the
second process recovered the first challenge, the original of a copied
and restored file and a 16 KiB replacement document. The external verifier
matched the first challenge and checked the whole-disk digest stayed the
same on reopen. The medium and key are disposable lab data. These timings
include firmware and the exchange with the controller and cannot be used
to estimate physical media latency. Fault cut tests remain host tests.

[Notes autosave transcripts](autosave.json) at 0d30c16cd9784eab023154ed2d1a4276b35bd4dc
with independently reviewed controller fb530373f0c725b5ae777c852cb6588a4a18ef56
and the same bootstrap digest. The new storage gates enforce the full ATA
command sequence and recheck virtio configuration on completion. The native
editor refused an early save and later committed a changed draft on the
hardware tick. The new process checked the exact name, bytes and revision 3.
Elapsed from last seed request to completion was 797 ms on ARM and 776 ms
on x86, including two commits and the 75 tick debounce. These are individual
emulator observations, not latency distributions.

## First native workspace

[Three frames per CPU](workspace.json) at 1f3d731089c98f799d15c11d6729938c30773f96
with reviewed launcher fb530373f0c725b5ae777c852cb6588a4a18ef56.
QMP returned PPM images of the emulated scanout at 320×480, 640×480 and
320×480. Both runs observed the same note, revision, editor instance, focus
and scroll anchor as text grew by eight bytes then three UTF-8 bytes.
Only pixel rows 195–212 changed in the resumed panel. Replaying the events
with tests/adaptive/portraits.rs at the source commit using each run's token
in the isolated host compiler matched every byte of the first three images.
Place that program's PPM stream in the evidence directory as reference.ppm
to repeat this check. These are emulated display updates with synthetic
input. The painted note is an original sample with an optional generated
cover. It contains no owner data.

This first workspace run used short synthetic fixture seeds and redrew the
whole main pane when typing. Launch, including two-dimensional buffer
initialization and the first save, took 3 and 4 ticks. Largest redraw took
5 and 9 ticks. Typing took up to 3 and 5 ticks. The framebuffer scratch
plus glyph cache occupied 1,415,680 bytes. The approximate 100 Hz guest
timer counts do not measure physical input latency. Review identified
the need for a fresh independent 128-bit seed, scroll by visual rows, stable
control identity, more than two commits and revalidation on document restore.

The first 50 adaptive service tests include deterministic comparison of
partial damage against a separate full render after arbitrary cursor and
text changes. They also cover full forward and reverse keyboard traversal,
stale input, crossed drag targets, scaled controls, restoration of the
active file or a parent directory and navigation through one long paragraph.

[Optimized redraw and idle](damage.json) at bcd849e6e392737f512304aa9ba24a211109ac34
with reviewed pin 8f88209c67772a192191971c394315d34e974b5f. Each workspace now gets
a separate fixture, and the service waits for as many transactions as the
client requests. Independent host replay matched all six frames. On both CPUs
the two text edits completed without crossing a 10 ms guest timer boundary,
and all 10 ticks of the test pause were hardware idle ticks. Resolution is
too coarse to infer a specific sub-tick cost. Resetting the board scanout
and repainting the full desktop still took up to 6 and 9 ticks respectively.
The changed launch times include receipt of the new seed and are not directly
comparable with the previous run.

## Daily session

[Four-app session](session.json) with launcher and source
163bf1e20e4c0439b70988bbc94cbe74c22d56c8, bootstrap digest
73db3be4728086188420db8b227f1df44b9068ae16bbc74de482027ad2c4a8d9.
Each user entered 39 binary input frames, edited the first note, waited for
autosave, created and saved a new note through Files and Notes, read it in
Terminal, switched input and display, then copied, created a directory,
moved, trashed and restored the copy. Settings changed the theme and text
size. Six captures per board include the 125% layout and return to touch.
The last frame predates the stop event. The old global “Unsaved” indicator
included pending directory and settings changes even on a saved note.
The follow-up split that status and repaints after the last commit.

Both runs made four commits with one on the inactivity timer. The maximum
event before stop took 4 ticks on ARM and 9 on x86. Each separate next boot
recovered the edit in both notes, the restored file at revision 4, dark theme
and larger text. The snapshot digests matched and the whole disk remained
unchanged during the read-only reboot. These are fresh synthetic workspaces
opened for independent verification. An existing owner disk was never used.
The emulator UI uses a limited original glyph set, grapheme handling for a
subset of Unicode and one active display. No full shaping engine, hardware
dock detection or assistive device certification is claimed.

The service replay feeds the same packets without hardware. Additional
failure tests preserve an in-memory draft after uncertain storage completion,
suppress automatic and manual retries in that state, and cancel a control
press when another touch changes the selection. Fractional presentation now
filters adjacent samples and bounds repaint by logical damage. Pixel tests
compare updates at interior and boundary coordinates against full rendering.

[Queue recheck](polling.json) at 907ea13342083f9653e88dc54de8d652ec98f495
on the same reviewed controller. The ARM session at a392986 had emitted
RAR-WORK:UNSAVED at stop and requested further input. Verification failed,
as intended. Its original failure code was ambiguous. x86 passed. The new
queue has an independent physical-counter deadline, a bounded poll per trap,
and never publishes a duplicate descriptor. A read-only review cleared this
change for the isolated recheck. Both new sessions and fresh mounts passed
with four acknowledgements, including one autosave. The slowest events
including the final repaint measured 11 and 8 ticks on ARM and x86.
This does not prove a specific cause of the earlier failure. Subsequent
changes in the session client count acknowledged commits only and latch an
initial provisioning failure as an offline, unsaved draft. The amended host
suites passed 55 workspace and nine scheduler, ELF and device-policy cases.

## Interrupted autosave and read-only recovery

[Audited results](recovery.json) at
`b0e72a1c6cc6bac8bb37d79f9f68c365c5f80a74` for both source and
independently reviewed controller. Controller SHA-256
`09beb30866fa63a2ec34f2446f6328ea9def0fec746ce5cff8b7b437b45dbebb`.
Use the [recovery profile](../../../tools/rar-lab/adaptive/README.md#interrupted-storage)
and the offline audit for each board.

Both boards built the same bytes twice per board. On each one the writer
committed two versions to the real emulated block device. During timed
autosave of the third version a separately compiled user-mode adapter
flushed the cleared header and the first data sector, then refused sector
two. The writer reported uncertainty, blocked a repeated save and accepted
another in-memory edit. From the last seed exchange to the offline status
screen took 835 ms on ARM64 and 796 ms on x86-64, including both commits,
the autosave delay and drawing.

Both fresh guests mounted generation 2 read-only, returned the first
challenge, showed the previously saved text and rejected changes. Each
reader left all eight MiB of its disk byte-for-byte unchanged by SHA-256.
All four frames matched the independent host rendering. Host tests also
substituted failures at each earlier I/O step to ensure they could never
count as a successful injection. This validates this specific prefix
interruption. Physical device behavior and power-loss guarantees remain open.

## M7 connected services

[Connected protocol, provider and paired-device evidence](connected.md)
includes recovery in both ARM64 ↔ x86-64 directions and fresh-disk checks.

## M8 and M9 • Optional applications

[Program coverage, guest evidence, costs and limits](applications.md)
includes signed Android packages and Linux ELF programs on both boards.

### Native interaction replay

[Run records](profiles-native.json) from source
`2106c581a1cc6a3c331022c7f5c139786f523582` used the reviewed
`8aeff92c76107239f666ce31156102e4a44ed0b8` controller. Both ARM64
and x86-64 processed the 39 input frames, including the controller's
per-run text. Across the two boards all 12 captured frames matched the
replay and both fresh readers matched the reconstructed saved trees.
Each session committed four times including one timed autosave. The
maximum observed active dispatch interval was two 100 Hz clock ticks
on each board. This interval includes synchronous work in the event
loop and excludes waiting for the next frame. It is a coarse virtual
clock measurement.

### Fractional density

At `0b20ac38a087d0ebbef0728f29f3d55247156f70` the
[native session](density-native.json) matched all 12 physical pictures
and both complete tree hashes on the two boards. Each recorded four
commits including one autosave and a maximum of two active event ticks.
A host regression found that the last antialiased row of a rounded sheet
could blend with old contents. The corrected opaque region is shared by
the background and surface painters. Tests compare fresh and incremental
physical frames and cover every edge position of the tested display sizes.

[The comparison program](../../../tests/adaptive/density.rs) renders each
scene through the earlier bitmap filter and the direct physical painter.
Each path gets one warmup, then 31 timed full renders in alternating order.
The medians below are microseconds, rounded to the nearest unit, at the
same source revision. They cover host CPU composition and sampling only.
They exclude display I/O, guest execution and dropped frames. The cloud
build container ran this command with no display or filesystem passthrough.

```sh
rustc --edition=2024 -D warnings -Copt-level=2 -Coverflow-checks=yes tests/adaptive/density.rs -o /tmp/density
/tmp/density >/dev/null
```

| Scene | 110% filtered | 110% direct | 125% filtered | 125% direct |
| --- | ---: | ---: | ---: | ---: |
| Notes 320 × 480 | 1464 | 961 | 1300 | 984 |
| Terminal 320 × 480 | 885 | 404 | 874 | 443 |
| Settings 640 × 480 | 2704 | 1794 | 1307 | 387 |
| Notes 640 × 480 | 2726 | 1797 | 1351 | 390 |

The 640-wide screen has a sidebar at 110% and switches to a single pane
at 125%. Compare both painters within one mode. This first series
predates the larger glyph masks for extreme sizes. The later cache has
separate small and large entries with a compile-time memory ceiling.

## Native application boundary

[Calculator and the native client protocol](../../interfaces/native-client-v0.md)
use a distinct unprivileged executable. A request and four response words
cross the process boundary. Only the workspace accepts input and decides
whether a result can be inserted in Notes. The client receives no note,
file name, selection, pixels or compatibility-service address. Only a
completed result can replace a native selection, as a single undoable edit.

[Two-board run](clients.json) at source
`f9fecf59092ed8f6ee29752fe3eaacdc4e4bbbf3`, using reviewed controller
`32f711083a64164703ce20acdff4b5bf073ddacc` with profile `clients`.
On each board the lab built two identical copies **of each composition**.
The four mixed and native-only images used one Calculator binary per ISA.
Each board continued its private disk through three fresh boots.

1. Calculate 7 × 2, leave it open while upgrading Trail across the
   application boundary, return to 14 and close the optional service.
2. Boot without the compatibility executable. Exercise word selection,
   division by zero, a fresh input derived from the lab challenge,
   redocking, explicit transfer to Notes, undo, redo, percentage entry,
   theme, size, scale and durable save.
3. Restore the optional service. Verify the new note contents and the
   untouched app volume, reopen Trail on its original path, advance the
   saved count from three to five and check the new Calculator starts at zero.

The guest confirmed closure of the optional worker on both mixed boots.
All six runs ended with the independent terminal acknowledgement,
deliberate Calculator display fault, dead channel, return to Notes and
matching native state. The host reference rebuilt from the same revision
replayed both input traces. All 48 captured frames and six end states
matched. Each board completed 5, 24 and 1 Calculator requests over the three boots.
All 60 exchanges completed within their starting 100 Hz tick. The clock
cannot resolve the individual latencies. No physical timing is inferred.

| Measurement in bytes | ARM64 | x86-64 |
| --- | ---: | ---: |
| Calculator ELF | 29,024 | 29,248 |
| Calculator mapped image | 28,672 | 28,672 |
| Calculator maximum sampled stack | 368 | 304 |
| Native workspace mapped image | 1,503,232 | 1,560,576 |
| Mixed workspace mapped image | 1,785,856 | 1,826,816 |
| Mixed workspace maximum sampled stack | 2,173,792 | 2,172,160 |

Stack samples are lower bounds. Each task has a separate 3 MiB stack
reservation. Mapped images exclude that reservation and board overhead.
The mixed workspace uses size optimization. The native binary does not
link the optional guest interpreter.

An [earlier x86-64 run](client-baseline.json) at the controller revision
passed before review tightened failure handling. The final source retires
a malformed, late or unconfirmed channel, clears both queues and prevents
delayed replies waking the workspace. A preempted client may finish a
25-tick park before observing closure. This does not hold the workspace.
Unit coverage includes abandoned requests, isolation from storage and
application queues, late payloads, terminal sequence exhaustion and
80,000 consecutive operations. The separate host arithmetic check compared
32,000 expressions with a rational oracle including rounding and refusal.
The supported decimal profile has 12 input digits and six fractional places.
There is no general installation service or third-party native ABI here.

## Keyboard and mouse through the virtual hardware

[Initial captures](seat-baseline.json) at 192e2bdd1cdbfb7a64d04244b5a7863ef5e98981
and [reviewed follow-up](seat.json) at f54950adf4bc6bc8c137aa9e1faedecad1351aeb.
The independent reviewer cleared both with controller 192e2bdd1cdbfb7a64d04244b5a7863ef5e98981,
SHA-256 `414f568ad18c0df395e1fa6aebeead5cf8fdf46ccd38d83c0da2eaf23ea51c18`.
Use scenario `seat` and the [lab instructions](../../../tools/rar-lab/adaptive/README.md).
See the [transport and session boundaries](../../interfaces/virtual-input-v0.md).

Each board built twice to identical bytes and started with a blank disk.
A touch edit in Notes survived docking. Synthetic keyboard and mouse
actions entered through the emulator input devices. The user typed a
challenge-derived string, corrected a typo, selected text, moved focus,
cancelled a pointer press outside its target and used Save once. After
another edit the user held Save and disconnected without releasing.
The cursor and capture vanished, the kernel denied further input and
the draft remained dirty. A touch edit then autosaved. A fresh read-only
boot reproduced the complete document hash and left the disk unchanged.
The host replay independently reconstructed the application input and
compared all twelve display captures per board, the change count and
the stored snapshot at each revision.

| Follow-up measurement | ARM64 Virtio MMIO | x86-64 i8042 |
| --- | ---: | ---: |
| Reports / redraw dispatches | 72 / 41 | 72 / 41 |
| Largest report batch | 6 | 6 |
| Empty polls during input | 72 | 78 |
| Idle ticks / observed idle interval | 12 / 12 | 12 / 13 |
| Median / p95 / max ticks | 0 / 3 / 3 | 0 / 3 / 3 |

A tick is 10 ms. Samples cover a successful poll through dispatch and
any synchronous saving and scanout. They include releases and ignored
reports. They exclude the wait for input, host command delivery and any
physical display delay. The initial run had maxima of three and four ticks.

Review tightened the masked interrupt precondition, failure cleanup,
partial packet expiry and queue validation. The follow-up guest and
replay check the held action and its deadline, and failure of the batch
query takes the draft recovery path. A new host test keeps a Notes
selection alive when dragging takes focus from a control, without
extending the original capture. The reviewed follow-up passed 111
workspace, 36 kernel and 31 lab boundary tests plus specification checks.
All inputs were synthetic. Panel touch and display transitions still use
the experimental connector. Physical keyboards, hubs, USB, power use
and physical hot-plug are outside this evidence.
