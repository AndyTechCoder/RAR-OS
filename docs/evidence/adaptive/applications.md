# M8 and M9 • Application evidence

## Initial four combinations

[Machine-readable baseline](application-baseline.json) for source and
reviewed controller `c7163dec6999477d8952b2bd3560992e2f1d7f2e`, launcher
SHA-256 `602fa9a483e4ad8f83be5f0956b55b53dd0a4aa8b95601e15094ec347758585a`.
The [cloud lab](../../../tools/rar-lab/adaptive/README.md) used its
two pinned, offline images. Each board produced the same boot artifact
twice per application CPU. A fixed set of ARM64 and x86-64 program
bytes ran on both ARM64 virt-7.2 and x86-64 q35. Each combination used
a new synthetic disk and a new, distinct challenge on each of two boots.

All four combinations passed the following checks.

* The first boot rejected an altered signature, an unsupported input,
  a disallowed request, a memory fault, a runaway program and a callback
  error. It hid paused content, resumed, rejected old actions and retired
  an app when the trusted broker revoked access. The test account had no
  installations in the interactive account.
* Open Notes, enter a challenge and save. Grant notification and approximate
  location rights, run Trail log including its JNI distance calculation,
  dismiss a notification without activating a control underneath, replay a
  stale click, dock the same activity, pause, resume and update. Remove
  notification consent. Check the increment changed from one to two miles.
* Exercise the original Reading list progress bar, the adapted Pocket card
  UTF-8 editor and Back, Field journal input across docking, a graphics
  update in Coast and the child process in Process log.
* Reboot into a new shell and a new worker. Check Notes and private state.
  Explicitly choose direct interpretation of signed inputs, including the
  already updated app. The separate implementation must preserve the
  measured content. The retired release remains refused.
* Each boot ends by making the optional service access an unmapped storage
  address. The kernel retires only that task. The native client verifies
  both queues are closed, the exchange is erased, the live-task mask is
  correct, Notes still renders and another native save is acknowledged.

For each run the verifier matches both ordered event sequences, build
outputs and ELF segment measurements. A separate offline host build at
the **same source revision** replays the guest challenges over the same
service code. It uses test queues and a memory store and has assertions on
app behavior. It supplies the SHA-256 of each expected PPM and two semantic
digests. All 68 QMP images and eight semantic digests matched. This checks
guest integration, persistence and scanout against a reference execution.
Agreement between these implementations of the test harness does not
independently certify platform compatibility. No Android or Linux OS
image, Play Services or vendor package was involved.

## Initial costs

The kernel timer is 100 Hz. Report ticks for a complete dispatch plus the
first painted view after confirmation. Zero means no tick boundary was
crossed. The 28 observations per virtual board include 12 adapted opens,
12 explicit direct opens and four automatic fallbacks. This mixes
installation, upgrades and reopenings. Event maxima include application
effects. Mode changes, openings and ordinary events are disjoint categories.

| Virtual board | Open min / median / max | Dispatch median | Paint median on open | Slowest other event | Slowest mode change | Largest redraw |
| --- | --- | --- | --- | --- | --- | --- |
| ARM64 | 1 / 5 / 11 | 2 | 2 | 11 | 4 | 8 |
| x86-64 | 1 / 7 / 14 | 1 | 5 | 13 | 11 | 11 |

| Virtual board | Program | ELF bytes | Mapped bytes | Deepest sampled stack bytes |
| --- | --- | ---: | ---: | ---: |
| ARM64 | Native shell | 655792 | 1703936 | 2146768 |
| ARM64 | Worker | 957232 | 1019904 | 656144 |
| x86-64 | Native shell | 721832 | 1769472 | 2120048 |
| x86-64 | Worker | 982136 | 1044480 | 610472 |

ELF mapping sizes include page rounding and zero-fill. Stacks are separate
3 MiB guarded reservations. Samples at traps give a lower bound on actual
peak depth. The shell's frame and glyph cache occupy 1415680 bytes within
its stack. Per-open engine statistics include guest instruction counts,
translated operations and the engine's own memory measure. They cannot
be summed into physical RAM usage. These are emulated lab measurements.
They make no claim about frame rates or energy on a consumer device.

## Scope and provenance

See [accepted program forms](../../interfaces/universal-formats-v0.md),
[isolation](../../interfaces/runtime-isolation-v0.md) and
[adaptation](../../interfaces/adaptation-v0.md). The two languages,
instruction sets, signatures, manifests, drawing and service conventions
are implemented in RAR-owned code. The [synthetic suite](../../../tests/compat/)
is generated from the original programs in that directory. The offline
test signer and certificate are public fixtures. No trust in a publisher
is inferred from a self-signed certificate alone. There is no third-party
installation channel in the lab profile. Linux-based development tools
and emulators are outside the system and application implementation.

## Storage review and worker size

[Second run on each board](application-scratch.json) for
`b262e8435567c0c560afdc6cdb309a020229357b` reused the same reviewed
controller with the x86-64 app set. All 34 rasters and both pairs of
semantic traces still matched the separate replays. The Android planning
buffer, with its nonzero instruction sentinel, now lives in the active
call. The remaining static scratch can be zero-filled by the loader.
Observed changes from the corresponding x86-64 app baseline follow.

| Board | Worker ELF bytes | Mapped worker bytes | Deepest sampled worker stack bytes |
| --- | ---: | ---: | ---: |
| ARM64 | 957232 → 536928 | 1019904 → 978944 | 656144 → 656160 |
| x86-64 | 982136 → 561904 | 1044480 → 1003520 | 610472 → 576320 |

The same change verifies the older encrypted tree as well as its header,
freezes both submission paths on an unconfirmed save, and repaints after
a presentation expires during input. Host tests exercise loss of the
save acknowledgement behind another application and at close. The fixed
application journeys exercise healthy storage. They do not inject the
timeout. Read-only review also identified two timing corners addressed
in the following source change. Check receipt time after dequeue and give
each bounded input read a fresh clock after any synchronous service. The
native workspace can remain idle through a long failed save.

## Aligned memory and deadline checks

[Both kernels and user images](memory.json) at
`3bc0c0f944bc4f31d32e44736179e756e7f9af3f` passed the workspace
and x86-64 application profiles using the same launcher. The new
freestanding copy routines transfer whole aligned words, handle
overlap direction and preserve uninitialized padding. Host tests cover
117912 overlapping and disjoint moves, canaries at every pair of
alignments, null pointers with zero counts and initialized words within
partially initialized storage. The optimized host object had no unresolved
symbols. Reproducible builds and actual guest behavior were tested separately.

Both ARM and x86 hardware idle counters advanced for all ten measured
ticks. The native typing measurement crossed zero tick boundaries on both.
Full workspace redraw maxima were 5 and 9 ticks respectively. The 34 app
and six workspace captures matched the reference runs. Median app launch
dropped from 6 to 5 ticks on ARM and 7.5 to 6.5 on x86 compared to the
previous x86-64 app set. Fourteen installations, updates and reopens per
board are too few to attribute a one-tick difference to any single change.

All four runs went through the [offline audit](../../../tools/rar-lab/adaptive/audit.py).
The same audit reproduced the six earlier application runs, adding input and
program digests to those summaries. The tightened workspace check initially
received three reference frames plus four unrelated design samples. It
refused the extra bytes. Separating the three matching reference frames
from the complete portrait stream passed without rerunning a guest.

## Incremental redraw

[Retained presentation](repaint.json) at
`97da3f81584958ee3670110901cb42b033f21954` passed on both boards
with x86-64 programs and the same approved controller. All 34 guest
rasters and four semantic digests matched. In each replay the reference
also recomposes a clean full frame on every input and compares it to the
incremental buffer. Both boards agreed on every pixel count.

| Journey | Screen presentations | Full | Partial | Submitted pixels | Full redraw equivalent |
| --- | ---: | ---: | ---: | ---: | ---: |
| First boot | 47 | 30 | 17 | 8089646 | 10137600 |
| New boot | 40 | 27 | 13 | 7677020 | 9523200 |

This avoids 19.8% of the logical area sent to scanout. The painter skips
fully hidden regions of the backdrop and shadows, precomputes repeated
arc boundaries, and fills the solid spans of rounded rectangles directly.
A separate area is retained for the text field, not its value. A permission
check is still required on a frame with no pixel changes.

| Guest ticks, before → after | Median open | Slowest open | Slowest other event | Slowest paint | Slowest partial paint after |
| --- | ---: | ---: | ---: | ---: | ---: |
| ARM64 | 5 → 2.5 | 11 → 9 | 11 → 7 | 8 → 3 | 1 |
| x86-64 | 6.5 → 2 | 13 → 8 | 12 → 6 | 9 → 2 | 1 |

These runs use different synthetic challenges and share the cloud machine
with other bounded tasks. They are observations for this script at a 10 ms
tick, not performance guarantees. Review of other event sequences found
that an old pointer damage hint could outlive a failed native autosave.
The next change clears the hint on page transitions and updates the
affected scrolling and sidebar controls on navigation and Delete. All 226
combined host checks passed after the fixes, including the offline draft,
scaled pointer edges, revoked views and complete replay of these journeys.

## Touch text and application continuity

[Expanded input runs](touch.json) use reviewed controller and source
`b0e72a1c6cc6bac8bb37d79f9f68c365c5f80a74`. Each CPU ran both
application architectures. Each run used two boots of the same assigned
volume, 82 then 58 input frames, including one deliberately stale event.
The controller chose key coordinates for three fresh eight-character
challenges independently of the UI. These characters arrived as taps.
The scripts also cover accent selection, case changes, correction,
Done and Send, an application update, a physical keyboard and a 125%
touch display. The second boot reopens saved state in direct execution.
All eight semantic digests and 92 guest scanout captures matched the
host replay of the same sources. The replay also compared full and
retained presentation on every accepted frame.

| Journey | Full paints | Partial paints | Submitted pixels | Whole-frame pixels |
| --- | ---: | ---: | ---: | ---: |
| Provision | 35 | 46 | 9961846 | 15360000 |
| Reopen | 37 | 21 | 9353332 | 11679744 |

The four runs agree on area. This script submits 28.6% fewer logical
pixels than drawing the entire screen at every presentation. It covers
more typing than the previous measurement. Compare each result against
its own full-frame denominator. It does not measure a battery or GPU.

### Switching profiles and ending access

[Four runs](profiles-apps.json) at
`2106c581a1cc6a3c331022c7f5c139786f523582` used the reviewed
`8aeff92c76107239f666ce31156102e4a44ed0b8` controller. Each of the
four device and program CPU combinations saw 93 and 71 input frames
across two boots. Trail updated under Personal and opened separately
under Work. Ending access invalidated the invocation. Work retained
its own version and progress through a direct reopen. The switch uses
synthetic local profiles and a fresh broker session. This does not
prove user authentication or protection against access by someone
holding the unlocked device.

Across all combinations, 64 launches ran, all 104 display captures
matched replay and all eight model digests agreed. For one two-boot
journey, 94 full and 69 partial paints covered 23,938,890 of 31,801,344
logical pixels, a reduction of 24.7% against full recomposition.

### Physical density on both boards

[Four application runs](density-apps.json) on
`f88e2302c1963cc9f1fea2adb00d1ddee89a6fe1` used the same reviewed
`8aeff92c76107239f666ce31156102e4a44ed0b8` controller and the same
profile-switch journey, now with physical-resolution text and curves.
All 104 captures matched the independent compositions and all eight
model digests matched. The display buffer plus font cache fell from
1,415,680 to 1,411,584 bytes. Tests measure the largest 40 px faces,
including W, y, j and accents, against a larger reference mask.

| Virtual board | Opens | Median dispatch | Median paint | Median open | Maximum open |
| --- | ---: | ---: | ---: | ---: | ---: |
| ARM64 | 32 | 1 | 1 | 3 | 21 |
| x86-64 | 32 | 1 | 1 | 2 | 10 |

Units are virtual 100 Hz timer ticks. The earlier medians were 2 ticks
on both boards. This experiment establishes sharper fractional output
and a memory saving. Guest timings do not establish faster launches.
The slowest open on each board was Coast in the x86-64 program set,
a direct graphics fallback that executed 53,163 instructions. On ARM64
17 of those 21 ticks were spent in dispatch. Do not infer physical
performance from emulator timings.

## Remove the worker, keep working, restore it

[Removal evidence](removal.json) at a95a1cadd725 uses the independently
reviewed controller at the same revision. All eight builds completed.
Each full and each native-only pair matched on its own board and the
artifacts differed between the two configurations. Both ARM64 and
x86-64 completed three consecutive cold starts per disposable disk.

1. With a cross-ISA program, open Trail, grant storage, notifications
   and coarse location, add a mile and update. Add two more miles.
   Deny the older version, dispatch shutdown and confirm worker retirement,
   dead queues, a cleared exchange and a return to native Notes.
2. Without the worker, select Saturday in the first line by touch,
   keep the selection visible when docking, copy and paste at the end,
   append the fresh token and save. The private application area was
   byte-identical before and after this boot. The document area changed.
3. Back on the original artifact, verify the same native document tree.
   Open Trail v2 directly, with new approval for view and storage only.
   Check three miles before the tap and five after, with location off.
   Refuse the older signed release again.

The host replay matched all 30 scanouts, four application model digests
and presentation counters, and six before/after document tree pairs.
The audited transcripts exclude a panic or the deliberate storage fault.
This revision confirms dispatch and retirement. A protocol error could
also exit the worker without a distinct reply. This is removal by boot
configuration with retained data. It does not erase private data or
modify the active boot image.

[Shutdown acknowledgement rerun](removal-ack.json) at 1b45cbe6b710 uses
the same reviewed a95a1ca controller. Each of the four full-image boots
also requires the worker's typed reply before final release and kernel
retirement. All six boots and eight builds passed again with fresh input.
Both native-only boots kept the private area byte-identical. All 30
readbacks matched, including the cross-display selection and fresh edit.
A missing reply, wrong reply, failed dispatch, failed release, repeated
request and disconnect are covered separately in the host harness. The
same revision fixes bundled pointer clicks on inactive areas. The host
compares both cursor positions with a full redraw at all four edges.

## Compiler interoperability and execution time

The [Sum application build record](checksum-build.json) is for b958c9f4de1a.
See [the original program and reproduction procedure](../../../tests/compat/README.md)
and [the admitted ABI](../../interfaces/compiler-abi-v0.md). Each ISA and
revision reproduced its object listing and stripped 8616-byte executable in
two separate build directories. The only retained executable form is the
hexadecimal fixture. The initial unsigned object failed a dependency
check because it would need a panic handler. An explicit length overflow
branch fixed that without turning off the compiler's overflow checks.

At a9e600fd86c3 the pinned offline host ran 61 compatibility tests,
including raw and translated execution, and 278 combined tests. These
counts overlap. The 73 regenerated reference vectors matched. The
independent structure check verified 22 original static executables.
Tests compare every register and memory byte after each admitted
operation on both architectures, including both revisions and five
scripted service behaviors. Separate process tests exercise EOF,
one-byte progress, failed reads, failed writes, zero-progress writes,
fragments, pause and resume at a blocked read, admission, a revoked
display grant and fuel limits. The only rights requested are VIEW.
The independent review confirmed the four artifact hashes against the
signed headers and noted an ELF header ordering check and an oracle
edge case around LF at the limit. See the follow-up tests for both.

[Host graphics timing](cpu-host.json) compares b958c9f4de1a with
a9e600fd86c3. The workload is the first frame of the unmodified Coast
program in direct execution. Each batch measures 31 runs after one
warm-up. Verify the 40,960-byte frame against its SHA-256 each time.
The clock covers the call to run the already admitted process up to
its first input wait. It excludes signature checks, setup, the host
oracle, native presentation and guest IPC.

| Software CPU | Instructions | Previous median | New median | Change |
| --- | ---: | ---: | ---: | ---: |
| x86-64 | 53,163 | 2.879 ms | 2.033 ms | −29.4% |
| ARM64 | 53,170 | 1.285 ms | 1.085 ms | −15.5% |

Numbers are the medians of four batch medians per version and ISA on
the same cloud host. Program metadata grew from 33,488 to 34,512 bytes,
including the 1 KiB PC index. The first expanded representation measured
43,728 bytes. Compact operands recovered 9 KiB. These observations apply
only to direct Coast, on the pinned host, at this revision.

To reproduce, extract both trees beside one another in an isolated
build container, with the same core, services, SDK and tests directories.
Supply only the new throughput.rs and its module declaration at the
end of the old tests/compat/process.rs. Compile each services/compat/lib.rs
once with rustc --edition 2024 --test -Copt-level=2 -Coverflow-checks=yes
-Dwarnings. Run only throughput::draw_cost with --nocapture and
RAR_CPU_CLOCK=31 in old, new, new, old, old, new, new, old order.
The two final fields report instructions and bytes in the Program value.

[Guest regression at a9e600fd86c3](cpu-boards.json) used controller
a95a1cadd725. The four board and application ISA combinations completed
eight boots and 64 measured opens. All 104 readbacks, eight application
model digests and damage totals matched independent host replays.
One additional x86-64 launch attempt with nonce 9ce041f2 stopped in
QEMU before emitting guest bytes. Its standard error reported a thread
creation resource failure. Both builds matched. The separate rerun with
nonce 0bec0f94 used identical artifact bytes with unchanged sandbox
limits. Only completed runs contribute to the measurements.

| Board | Program | Median open ticks | Maximum ticks | Coast dispatch ticks, fallback / direct |
| --- | --- | ---: | ---: | ---: |
| ARM64 | ARM64 | 2 | 5 | 2 / 2 |
| ARM64 | x86-64 | 3 | 8 | 6 / 6 |
| x86-64 | ARM64 | 2 | 5 | 3 / 2 |
| x86-64 | x86-64 | 2 | 5 | 3 / 3 |

One tick is 10 ms. Guest scheduling, timer phase and host contention
vary. These are individual lab observations for the existing catalog,
before adding Sum to the launcher. The interleaved host timings have
a narrower scope and more repetitions.

## Expanded application library

[Guest replay at f00249038ae2](compiled-library.json) used the approved
a95a1cadd725 controller. The previous applications script on ARM64
with ARM64 programs and x86-64 with x86-64 programs exercised four
boots. All 52 readbacks, four model digests and redraw totals matched.
The native picker now offers a view switch and an additional installed
program. These particular guest actions still open the previous set.

The host conversation exercised both routes of the compiler-built Sum
program on both target ISAs. It submitted hello, observed 4F9F2CAB and
a byte count of five, upgraded the release with explicit consent and
compared the new output against independent arithmetic. It accepted
touch and keyboard entry across docking and scaling. The same suite
covers the compact library height boundary, focus when a row drops
out of the shorter list, and profile selection. All 283 combined checks
and the specification checks passed at f00249038ae2.

Independent review cleared the existing guest paths. It also identified
an EOF shortcut that could hide an unsubmitted local line. The shell
now ignores EOF while the user still has a draft. The regression checks
that even the exchange count stays unchanged. A follow-up for the
expanded guest test requires the semantic record to distinguish list
and grid, keyboard selection and the exact release under review.

## Home, Detail and the upgrade boundary

[The activity contract](../../interfaces/activity-result-v0.md) preceded
the second Android screen. At e80062cedfff the host bytecode and lowered
paths both ran the new launcher and child. The follow-up connects all
three signed versions to the isolated worker, version selector, trusted
review and display. The command picker tracks list and grid mode,
selection, package digest and release. Each view digest binds the active
release, available update, pending request, callbacks and returned value
alongside the view tree. This information carries no grant authority.

The staged source tree bcec91f01e938ba3f6b048662f08879cc4f5dcfa passed the
adaptive section of the pinned host job in isolation. All 17 lab boundary
tests, 294 combined tests and the eight focused Rust test sets passed.
The two combined outputs used 7020 KiB with size optimization and debug
and overflow checks. This is a local reproduction in the approved cloud
container. A GitHub Actions workflow run is a separate result.
The fixture builder independently regenerated the 97 inputs including
the staged preference probe. The eight compact tiles and 18 contrast,
size and route examples were checked using the host render path.

Review identified a late callback failure that could replace the previous
successful history with a partly advanced one. A failed transition now
retires the invocation, clears the live delivery and preserves the last
completed count. A regression fails the last instruction of the second
round trip. A second regression keeps a parent preference editor alive
through 24 child writes to the same key and abandoned child edits. Only
the parent's own commit publishes its staged value. Tests include a
denied save, blocked upgrades with a child or dirty field, cancellation,
a route change and the second upgrade with an original progress control.
These are host checks pending the expanded two-boot board journey.

## Checksums and return values on both virtual boards

[Board records](routes.json) at
54d61cc62c0bf9404fcf0e793ea7aa126f2ed419 use that same independently
reviewed source and controller pin. Its controller SHA-256 is
439ce7939a4f3f4ed9b6c3f9ebc76f706b20986c5161c91c5137be5db43728cc.
Both ARM64 and x86-64 boards ran each app architecture. All four
build pairs reproduced. The 12 and 10 captures per pair of boots
matched all 88 full raster references. Eight state digests and eight
sets of damage counters matched the pinned host replay. Host and guest
share the model and renderer. Independent checks enforce specific
outcomes for every selected callback, edit, result, progress indicator,
byte count and checksum. Replaying is distinct from testing third-party
devices or popular apps.

The two signed releases of Checksum handled the public challenge on
both app architectures, including a line crossing its internal read
boundary. Each board handled a stale Back, an abandoned child edit,
a completed result across display changes, pause, explicit save,
upgrade, and a second upgrade with an unsupported control. The latter
ran the original execution path. Denied storage stayed denied. The
trusted shell retained the draft until explicit discard. A fresh open
then returned the saved stop. Neither package could reinstall its
first release. Each boot then contained a worker fault and returned to
native operation with authenticated storage.

| Board | Opens | Adapted | Direct | Fallback | Median open | Longest open | Longest action |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| ARM64 virt | 24 | 12 | 10 | 2 | 2 | 6 | 3 |
| x86-64 q35 | 24 | 12 | 10 | 2 | 2 | 5 | 3 |

Times are 100 Hz guest ticks for these inputs only. Open includes first
paint after approval. Zero means no tick boundary crossed. Peak sampled
shell and worker stacks were 2,202,800 and 661,184 bytes on ARM64,
2,169,216 and 579,952 on x86-64. Samples are lower bounds. The render
allocation was 1,411,584 bytes on both.

The pinned host job passed 299 combined tests and eight focused Rust
suites, with 7096 KiB used by the two combined outputs. The 18 lab
checks and specification checks passed. Static review covered the
private receipt-gated checkpoint, layout matrix, dirty state protection,
new events and pin. The evidence reader now compares and hashes the
same bounded reference bytes. Rechecking the previous workspace,
recovery and density records with this change also passed.

## Postcard and extended connector input

The [baseline records](postcard-baseline.json) use source and independently
reviewed controller `f2927ffb5b0b7cdbef8a3e087cee37ba2d9c647f`.
Its controller file has SHA-256
`3b90b9420f74151c522806028d7d086adfd55c519507f027ad90da651ee42959`.
Use the [Postcard lab recipe](../../../tools/rar-lab/adaptive/README.md#orientation-and-long-sessions).
The offline verifier at `34f9e1fabc1cfa7387b30bf554e5e038411b7ad2`
corrects a review finding before accepting these records. The second
discard sheet persists across display loss. The verifier now requires
the exact three recorded states 14, 17 and 18. A mutation test checks
every insertion or omission of a discard state and every altered grant.

Postcard is an independently authored DEX application. It loads signed
resource tables and binary XML into two activities. Both APKs are the
same bytes on both boards and both application CPU profiles. They use no
JNI library. The [resource tests](../../../tests/compat/resources.rs)
compare explicitly direct and automatic execution, signed table and
layout changes, listener delivery, casting, retained edits and repeated
reflow. The [contract](../../interfaces/compiled-resources-v0.md)
lists bounds and platform differences. This does not establish general
Android SDK or arbitrary resource compiler support.

All four combinations produced identical builds on repetition and completed
two boots. The 88 virtual display captures, eight model hashes and eight
repaint summaries matched the host reference. The 2,240 accepted actions
include Stop on each boot. All 12 repeated input packets were rejected.
The first session uses touch, an actual pointer drag, copy, preview,
cancel, pause and resume across both source layouts. It then reopens in
direct mode and verifies clipboard isolation. The test moves through a
256-character string one cluster at a time, inserts the challenge at a
known offset after generation 255, extends a selection, rejects a stale
save and replaces the selection after generation 511. The serial preview
is bounded. The model hash and full-frame checks continue to the end.

An approved update uses the original renderer for the complete second
release because its child uses an indeterminate indicator. A fresh
guest recovers the saved message, cancels an edit, opens with no storage
access, attempts to save and requires a discard decision. Fresh consent
restores the prior message. A second challenge survives another save
and a change of route. Both boots reject a v1 downgrade, contain the
optional task's storage fault and show the native workspace again.

| Board | Opens | Median and maximum open ticks | Maximum action ticks | Maximum sampled shell stack | Maximum sampled worker stack |
| --- | ---: | ---: | ---: | ---: | ---: |
| ARM64 | 14 | 2 and 7 | 3 | 2,174,256 B | 678,512 B |
| x86-64 | 14 | 2 and 6 | 2 | 2,187,456 B | 613,936 B |

The 28 opens include four adapted, twelve direct and twelve fallback.
These numbers include installation, updates and fresh opens on a
100 Hz guest clock. Stack samples are lower bounds on actual peaks.
Logical repaint areas count submissions, before any physical scaling.

### Editing after the selection repaint change

[Repeat on d361ff62](postcard-selection.json) with the same reviewed
launcher, keyboard sequence and four processor combinations. All 88
captures, eight model hashes and eight damage summaries again matched
their respective complete reference renders, including the fresh boots.
Nonces and the glyph widths of their corresponding edits vary between
runs. In the first boot of each pair, the 18 complete, 506 partial and two
skipped updates now submit 18,383,552 to 18,408,960 logical pixels out of
158,822,400. The baseline submitted 75,676,718. This saves at least 75.6%
of the submitted area. Guest composition took 16 to 19 ticks in aggregate
against 15 to 23 previously. These timing ranges overlap. The proven
saving is in area and excludes backend scale conversion and transfers.

## Sending text to Notes

[Four board and application CPU combinations](sends.json) ran the
[text sharing contract](../../interfaces/text-share-v0.md) at
70e5c20f50ff65dffeabc5a35711df283014f963 with the reviewed launcher
from that revision. All four produced matching binaries on repetition.
The shell uses size optimization across optional application profiles
to stay within its existing two MiB image reservation.

In the first boot the user edits Pocket card using a short Unicode
message and the fresh challenge. The update keeps the message and
adds Share. The translated Activity hands text to a trusted screen.
Cancellation returns without copying. A second attempt chooses Notes,
rejects stale input, ignores a fresh second tap in the same spot and
shows who can read the copy. Keyboard focus after docking and zooming
to 125 percent needs a fresh selection. Confirmation creates one
separate file. The user finds it through Files.

A fresh guest reads that copy, opens the updated package in direct
mode, appends a second challenge and shares again. Both copies remain
accessible. The native shell independently checks the contents. Each
boot rejects the superseded package, contains the optional task's
deliberate storage fault and presents the native workspace again.
In total, 216 accepted actions, four rejected packets, 88 full-frame
checks, eight state hashes and eight area summaries matched the replay.

| Board | Opens | Median and maximum open ticks | Maximum action ticks | Maximum sampled shell stack | Maximum sampled worker stack |
| --- | ---: | ---: | ---: | ---: | ---: |
| ARM64 | 6 | 2 and 5 | 2 | 2,220,864 B | 728,880 B |
| x86-64 | 6 | 2 and 5 | 25 | 2,172,880 B | 612,856 B |

On the 100 Hz guest clock, seven boots had paint maxima of two or three
ticks. The second x86-64 boot for the ARM64 application recorded a
25-tick paint maximum. Its complete renders and document bytes matched.
The data does not isolate a cause. Keep this tail observation when
evaluating responsiveness. These are small virtual-board samples,
with stack samples taken at traps and interrupts. They cannot bound
latency or stack use on a physical device.

The fixture checks reproduce 172 test files, including packages,
payloads and signatures. Host tests also cover wrong owners and types, result and
outgoing intent separation, callback failure, late revocation, storage
quarantine and concurrent editing. Only plain text and the native Notes
destination are enabled here. Native documents are shared between both
local profiles, and compatibility programs cannot read that workspace.

## A single location reading

[Four paired CPU combinations](location.json) at source and reviewed
launcher 9a6c037fa5ee5c922589a3236d262749d061c889 exercise
[foreground decisions and Android callbacks](../../interfaces/permission-result-v0.md).
The ARM64 and x86-64 boards ran each supported package CPU with two
boots, one fresh volume per run and two builds that matched exactly.
The original Lookout package is signed test data. The activity uses
DEX 035 arrays, permission APIs, a callback and location accuracy.
It does not include native code. This case measures bytecode execution,
independent of the native-library CPU tests.

The app initially receives display access alone. The native prompt
records selection separately from approval. Closing, declining, choosing
approximate or precise access, and losing the provider yield five
distinct results. A stale confirmation, repeated selection and Enter
without focus do nothing. Docking and scaling clear the choice.
Each read consumes access to both scopes. No consent carries over to
a later request or the next boot.

| Board | Package CPU | Synthetic accuracy | Median and maximum open ticks on board | Longest action on board |
| --- | --- | ---: | ---: | ---: |
| ARM64 | ARM64 | 286 m | 2 and 4 | 3 |
| ARM64 | x86-64 | 102 m | 2 and 4 | 3 |
| x86-64 | ARM64 | 140 m | 2.5 and 4 | 5 |
| x86-64 | x86-64 | 20 m | 2.5 and 4 | 5 |

The coarse value was 16,000 m throughout. On each board the two engines
agreed on each challenge. On the second boot both reported no recent
fix. There were 16 launches, 236 accepted packets, four stale packets,
744 exchanges and 88 screen comparisons. All matched independent step
expectations, retained and full presentation, model and area digests.
Each board contributed eight opens to its median. One guest tick is
10 ms. Maximum sampled shell and worker stacks were 2,237,456 and
679,600 bytes on ARM64 and 2,235,824 and 589,776 bytes on x86-64.

Review found that a failed provider call could leave the previous label
eligible for acceptance, and disconnecting during review could retain a
stale presentation. A failed or duplicate read now invalidates its turn.
A disconnected prompt retires before the next paint without a callback.
A decision also carries the prompt epoch at the broker, including when
two prompts share a deadline. The reviewed revision passed 384 combined
host checks, 32 lab checks, 206 regenerated vectors, 22 independent
structural checks and the specification checks. These results use a
simulated provider. They make no claim about real sensors or accuracy.

## A compiled Linux ABI checklist with two interfaces

[Guest measurements](packing.json), [compiler receipts](packing-build.json),
[unmodified guest screens](screens/README.md#a-checklist-and-its-original-terminal)
and [the application contract](../../interfaces/packing-list-v0.md).
The four board and program CPU combinations used source and launcher
`7df851a777a25380f8dadb5cccb306cb0c7f1814`. Reviewed controller SHA-256
`0a864a9080f92a43343ebd2734dd4ae6d96b364e2002195e552976c3e8144119`.
Both independent builds matched in each run.

An [original freestanding program](../../../tests/compat/packing.rs)
runs on the optional software CPU. The same machine code handles both
the RAR checklist and the direct terminal. The private file and every
output response have fixed limits. The adapter recognizes only the
registered, signed releases. It verifies the complete list, command
effect, revision and file checkpoint before presenting the next controls.
The [compiler study](../../../tests/compat/README.md) covers both releases
on both instruction sets, including an independent program-state oracle.
The first compiler attempt used indirect jump tables outside the admitted
subset. The reproducible build disables those tables.

Each pair of boots checked the following sequence.

1. Launch with storage off. Check exit 3 without a list. Grant storage
   with a fresh gesture. Check Passport once, reject a duplicate stale
   tap and rename Charger with an accented word and the first challenge.
   Keep the selection and draft across docking at 125%, pause and resume.
   Cancel the discard, save once and cancel a third-row rename.
2. Upgrade to version two. The stored Water label survives the changed
   default. Check the second row. Observe the same list from the direct
   terminal at revision five. Retire the old version.
3. Start a new process on the same disk with an independent challenge.
   Deny storage before reauthorizing. Recover the first label from the
   disk. Reject an invalid command without a write. Check Water and rename
   the first row with the new challenge, then exit 0. The adapted list
   shows all three checks at revision seven. Uncheck the first row using
   the keyboard. The terminal sees revision eight. Each boot also checks
   app isolation on storage access and returns to the native workspace.

All 88 captures, semantic transcripts and repaint totals matched the host
replays. They used the original input traces and separate expected-state
checks after each presentation. The eight boots accepted 280 events
including completion, discarded four stale inputs and made 1,300 exchanges.
The shell submitted 41,133,056 of 55,984,128 potential pixels with 92
partial frames and four skipped repaints. These results include the
initial views and the grant denials.

| Board | Opens | Adapted median / max | Direct median / max | Max action / mode / paint | Sampled shell / worker stack in bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| ARM64 | 16 | 1 / 2 | 1 / 3 | 6 / 2 / 6 | 2,192,000 / 679,600 |
| x86-64 | 16 | 1 / 1 | 1 / 2 | 6 / 2 / 3 | 2,235,920 / 589,776 |

Units are 100 Hz guest ticks. Each route has eight observations on each
board. Maxima are independent. These stack samples may miss deeper
call paths. The CPU accounted for 68,479 bytes at opening
for the ARM64 program and 68,114 bytes for x86-64. This comparison cannot
establish speed on handheld hardware or compatibility with other ELF files.

The original terminal at this revision could hide the first lines with
large type on the short panel. It also wrapped right padding onto an
extra blank line. The retained guest images preserve both the original
text and the spacing of the measured build.
