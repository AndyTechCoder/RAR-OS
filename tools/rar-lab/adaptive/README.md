# Adaptive cloud lab

For the owner-approved, disposable Linux development cloud only.
Use [the M6–M9 contract](../../../docs/tasks/adaptive-m6-m9.md) and
[ADR 0042 proposal](../../../docs/proposals/0042-adaptive.md). Keep launcher
and source pins separate. A review of the launcher does not accept a guest.

## Provisioning

The build image starts with the same digest as Specifications. Check the four
Rust 1.95.0 distribution files against rust.sha256 from the 2026-04-16 channel
manifest at static.rust-lang.org. Compiler and standard libraries are Rust
project bootstrap inputs (MIT/Apache-2.0 with LLVM tool exceptions as applicable).
The only target runtime support is compiler-provided core and compiler builtins.
No C library, guest OS source or third-party crates are linked.

The launch image uses the M5 Debian digest. The lock lists Debian bookworm
amd64 packages from the 20260803T000000Z snapshot. The cleartext InRelease
was verified with sqv and the Debian archive keyring. Its main amd64
Packages.xz SHA256 is 9e0b5aabb2465b3d2e7a7fe27f9913846277833f7a2826e7767acccff5b588c5.
QEMU (GPL-2.0), OVMF (BSD-2-Clause-Patent and component terms), Debian
runtime packages and Python are host-side tools. Installed license files
are in /usr/share/doc in the tool images. Firmware is a virtual board input.

Provision in fresh cloud scratch. Fetch only the named files from
https://static.rust-lang.org/dist/2026-04-16/ and https://deb.debian.org/debian/
(or the signed snapshot) with TLS and verify hashes before Docker input.
Use build context containing only rust.sha256 and its four files, and launch
context containing packages.lock and the files at its relative pool paths.
Use the managed rootless daemon with the pinned bases, --network=none and
--pull=false when building each Containerfile. Rebuilds can change local OCI
identities. Review and pin both image IDs and executable digests before use.
The reviewed controller never pulls, builds or looks up an image by tag.

## Testing

Pure negative checks use `python3 -I -B tools/rar-lab/adaptive/tests.py`.
For a reviewed controller, use a trusted external bootstrap with two literal
40-digit commit IDs for the controller and source and the expected controller
file SHA-256. Run from /workspace/RAR-OS. Fetch the controller from Git before
executing any code. Do not execute a working tree script as a trusted launcher.

```python
# Use /usr/bin/python3 -I -B with the values from the independent review.
import hashlib, subprocess, sys
pin, digest, source, arch, scenario = sys.argv[1:]
data = subprocess.check_output(["/usr/bin/git", "--no-replace-objects", "show",
                                pin + ":tools/rar-lab/adaptive/controller.py"])
if hashlib.sha256(data).hexdigest() != digest:
    raise ValueError("unreviewed controller")
scope = {"__name__": "pinned", "TRUSTED_PIN": pin}
exec(compile(data, "<pinned>", "exec"), scope)
scope["main"](pin, source, arch, scenario)
```

Profiles are arm64 (virt-7.2, GICv2, PL011, ramfb, virtio-blk) and x86_64
(q35, OVMF, VGA, IDE). Both use single-vCPU TCG, 256 MiB guest RAM, synthetic
8 MiB data disk in private tmpfs, no network and no passthrough. A fixed
non-root compiler recipe runs twice. The pinned Modern FAT16 oracle constructs
the x86 boot disk. No untrusted host executable, script, package build hook or
candidate Dockerfile runs. Only one bounded guest artifact enters launch.
Each boot gets a fresh synthetic challenge after readiness. The workspace
scenario captures the three fixed display states via a private QMP socket.
Persistence starts a second guest on the same ephemeral data bytes.
The controller requires exact serial framing, completion and exit status.
These are transport checks. Interpret actual pixels, disk changes, service
responses and failure transcripts separately before accepting features.

Retain both build logs and artifacts, launch response, hashes, tools, phase
outcomes and runner identity in a unique directory in /workspace/work/rar-evidence.
Preserve partial results on failure. Diagnose the first missing record in
order. A SHA mismatch or container refusal is a failed run.

The managed rootless VFS daemon reports no cgroup driver. Docker requests
2 GiB and two CPUs but enforcement also uses affinity (CPU 0 and 1),
prlimit, serial trusted compiler invocations, aggregate compiler resident
sampling, bounded QEMU address space, 128 processes, 256 MiB scratch,
32 MiB individual files, 90 CPU seconds/process, 40 seconds/guest and
130 seconds/container. Budget up to 4 GiB for the build supervisor,
compiler, linker and scratch combined and 3 GiB in launch. The runner has
a separate 16 GiB outer cgroup. Never rely on Docker request values alone.

Each x86 episode starts with a fresh byte copy of the input image in bounded
/tmp. QEMU's automatic snapshot mode would write to /var/tmp on this Debian
build and is deliberately absent. Firmware variables also reset each episode.
The read-only container root remains enforced. Only data.bin is carried
between fresh boots inside a single persistence test.

For persistence, the reviewed controller generates an independent 128-bit test
fixture for the new synthetic volume, delivered in four fixed chunks over UART.
The second guest must read the first guest's challenge from a named document,
check the saved files and return without changing the device digest. The test
keeps no keys or user content from outside the lab.

## Interrupted storage

Only the recovery profile compiles with rar_interrupted. It exposes two
additional fixed boot selectors and a single fixed interruption point on
the native user-mode block path. See the
[document contract](../../../docs/interfaces/adaptive-documents-v0.md).
The writer reaches timed autosave, flushes a partial transaction, receives
an uncertain receipt and continues editing the in-memory draft. Its service
cannot publish the incomplete bank. A separately booted reader gates its
view on authenticated generation 2 with read-only authority. The reader
must leave the entire simulated disk unchanged. There is no physical read-only
device, guest command for arbitrary sectors or host-side patch to the media.

Rebuild tests/adaptive/recovery.rs from the source pin in the isolated
host-test image with the first challenge as its sole argument. Preserve the
two expected PPMs in order as reference.ppm. Check the run with audit.py.
Successful proof requires both exact screenshots, the complete ordered
transcripts including the first challenge on the second boot, equal disk
hashes, the autosave interval and the independently reproduced test build.

## Closed pair

The separate pair scenario builds each ISA twice at the same source
revision. The selected architecture sends and the other receives. Both
bounded artifacts are hashed individually and in order, and copied into
different files. No device file, directory or credential is shared with the
host. Within the launch container each emulator inherits only its own end
of a different connected, unnamed AF_UNIX datagram pair, in addition to
stdio. A bounded relay at the two remaining ends accepts only the fixed
private Ethernet profiles. No TAP, user-mode IP, listeners or forwarding.
The Docker network remains disabled. Both machines begin stopped. Validate
the QMP network inventory before starting either vCPU. No option or
command is chosen by a guest.

Task 0 gets its own fresh volume fixture. The launcher generates ephemeral
pair and endpoint seeds inside the disposable launch container. Evidence
contains status, lengths, checksums and hashes, never a packet dump or seed
transcript. Drop one client data segment, duplicate one later segment and
observe retransmission. Both machines must show the matching note, close
the session and power down. Boot a new reader from the receiving image
with no NIC. The only carried device is the receiver's data disk, and the
reader must leave its digest unchanged. Check all three file digests
against a separately computed expected document.

The two-guest phase shares a single bounded launch container. Keep the
same affinity, scratch and CPU limits and a 40 second deadline for the
pair. The launcher additionally checks the aggregate resident sizes and
maintains the 130 second overall wall limit, including the fresh reader.

## Optional application sessions

The reviewed branch controller accepts two additional fixed profiles.
The arch argument still selects an ARM64 or x86-64 RAR board. The
apps_arm64 and apps_x64 scenarios independently select the installed app
CPU. Both use the existing offline peripherals and disk. Each builds the
native application, optional runtime and kernel twice with rar_compat
and measures the three page-aligned sections of each user image. The
native profiles exclude this configuration and never build the runtime.

The launcher reads the synthetic inputs from its own pinned app_frames.py.
The source revision cannot supply a host command, a new script or a new
boot profile. The 93-frame first episode and 71-frame second episode include
one stale replay. Inputs use the same virtual connector as the native
workspace. Boot a new guest on the same synthetic disk with a different
challenge and no carried client state. At the end of each episode deliberately
retire the optional service, present a real native Notes frame and acknowledge
one further native disk commit. Keep the same per-boot and per-container
budgets. Check exactly 17 and 9 captures respectively. The first episode
adds one mile in a separate Work account on Trail version 1 after Personal
has used version 2. The second reopens both records, including a direct
version 1 in Work. It terminates the session from the trusted Access panel
and returns to Personal by keyboard. No active account number is logged.
Touch entry uses no injected text. The fixed controller taps fresh hexadecimal
characters on the keyboard in Notes, Pocket card and the direct terminal.
It exercises the accent layer, dismissal, a 125% scale and migrating a draft
to the physical keyboard. Each trace row contains the packet, the preceding
capture name and a challenge byte index for parameterized taps. A dash means
the field is absent. The first journal episode uses physical keys after docking.
All pixels come from private QMP screendumps.

Pure boundary tests compare the pinned gesture stream to the checked-in
test trace in tests/compat/session.hex. The host replay executes the same
signed packages over two bounded queues, checks trusted semantic state
and re-renders every captured view. The lab verifier compares each frame
and both semantic digests with a replay using the same two challenge
values. The replay contains no guest I/O, firmware, block device or
hardware instructions. It complements the independent boot and disk checks.

## Post-run audit

Use the separately reviewed controller ID, its bootstrap SHA-256 and
the exact source ID as **external** arguments. Keep raw run directories
in restricted cloud scratch. This postprocessor does not start a VM.

```sh
python3 -I -B tools/rar-lab/adaptive/audit.py \
    "$controller" "$controller_sha256" "$source" "$run1" "$run2"
```

Use a trusted tools checkout with the same gesture fixture as the
controller. An explicit historical hash also recognizes the c7163de
gestures. From that controller onward the audit reconstructs the
canonical source tar from Git blobs, verifies the pinned controller,
images, tools and Python command inputs, matches the recorded resource
limits and checks the bounded files. Build measurements must correspond
one-to-one to actual embedded programs. It runs the content checks in
verify.py, including ordered serial, raster and semantic comparisons.
Retain journal, command, log and replay digests in the summarized result.
These checks detect mismatched records. They do not provide remote
attestation or authenticate the machine that produced the record.

For a workspace run, retain the exact three host PPM frames in order as
reference.ppm. For a current native session run use the host test harness
in services/adaptive/lib.rs from the exact run source with edition 2024,
debug assertions, overflow checks and warnings denied, in the offline
test container. Run only `session::roundtrip_user_session` with
`--exact --nocapture` and RAR_NATIVE_REPLAY set to the first public
eight-digit boot challenge. Check the exit status. Save the SOURCE line
as below, then the NATIVE line with that challenge, six RASTER lines
(steps 3, 5, 14, 35, 36 and 38) and one TREE line from the test with LF
terminators. Use reference.txt. The audit compares complete PPM hashes
including scaled output and a digest of the full tree. Four earlier
sources listed explicitly in verify.py predate the native renderer
replay. They keep the prior geometry and cross-boot checks.

For an app run, use the same source revision in a fresh
offline host-test container. Build the Rust unit harness in
tests/compat/portal.rs with edition 2024, debug assertions, overflow
checks and optimization level 1. Run only
`conversations::replay::replay_app_session` with `--exact --nocapture`
and RAR_TEST_REPLAY set to `arm64,aaaaaaaa,bbbbbbbb` or
`x64,aaaaaaaa,bbbbbbbb`, substituting the actual two public challenge
values in order. The application CPU is the scenario suffix. Check a
successful test exit. For each JOB write one ASCII reference.txt in its
run directory. Its first line is SOURCE, one space and the source ID.
Append the exact JOB line, all 26 RASTER and two MODEL lines for that
job with LF endings, plus both DAMAGE lines. Controller b0e72a1 has
23 RASTER lines without app profiles. The prior c7163de controller
uses 17 RASTER lines. Its sources before incremental composition omit
DAMAGE. The two DAMAGE lines record the presentation work,
including the counts of full, partial
and skipped frames, submitted logical pixels and full repaint pixels.
The comparison uses the separately rendered host images at every input
and checks all five totals against the measurements inside each VM.
No logs, other tests or labels. Use separate files
for each run and never overwrite differing results.

For earlier controllers use verify.py to recheck content and reproduction
only. Older journals may predate image measurements or the new pinned
command layout. Keep the assurance level explicit in the evidence ledger.

For a native session, the strict audit requires the connector replay in
`reference.txt` even for historical inputs. It reads at most 1 KiB plus
one overflow byte, rejects symbolic links and non-regular input, and
records the SHA-256 of the same bytes used to verify the six pictures
and final document tree. Run against a private, completed evidence
directory with no concurrent writer.

### Removing the optional service

The removal scenario is available only with a separately reviewed pin
containing removal.py. Build the full image twice and the native-only
image twice on the same ISA from identical source. Supply the two
distinct, reproduced artifacts in order to one otherwise unchanged
launch sandbox, each at most 16 MiB. Keep the 32 MiB individual file
limit, 20 MiB output cap and existing time and disk limits. There is
one virtual machine at a time. The three boots use the same disposable
8 MiB disk inside the container and fresh guest RAM and firmware state.

The first boot uses a signed cross-ISA Trail update and requests a
voluntary worker shutdown. The second boots the image without the worker,
selects text in Notes, switches to a wider display with the selection
active, pastes and saves a fresh challenge. Compare both private storage
regions inside the launch sandbox with their prior bytes. The third
boot returns to the original full image with fresh consent, verifies
the version floor and reads the existing state in direct execution.
The supervisor chooses both artifacts, all 34 connector packets and
the 15 QMP readbacks. There is no guest choice of image, filename or
external device. Only the hashes of the disk and its two areas leave
the launch sandbox.

To replay, use the same isolated host harness as the app proof. Set
RAR_REMOVAL_REPLAY to the program ISA, a comma and the eight lowercase
hex digits of the second boot challenge. Use x64 for the ARM64 board
and arm64 for the x86-64 board. Select the exact test
`conversations::replay::removal::replay_removal` with uncaptured output.
Require success. Begin a new reference.txt with SOURCE, one space and
the source ID. Copy its exact JOB line and the 15 IMAGE, two MODEL,
two AREA and three TREE lines in emission order with LF endings. The
strict audit requires 24 lines total. It checks all three boot artifact
choices, both reproducible build pairs and the private region invariant
in addition to the input, timing, model, image and disk evidence.

### Compiled and two-screen programs

The optional routes_arm64 and routes_x64 profiles share the application
disks, offline device inventory, per-run limits and two-boot lifecycle of
the apps profiles. They use a separate fixed gesture list in routes.py,
with I and K as first-boot selectors and lowercase for the second boot.
No new I/O, executable or runtime permissions are granted. The number of
input frames is 63 and 53. Only the challenge bytes inside complete input
packets vary. Replay covers checksum v1 on both execution paths, its v2
upgrade and a 40-byte line spanning the program's input buffer. Waypoints
goes from v1 to v2 and v3 across the two boots. It exercises a private
child and Back, interrupted and restored focus, a denied save, an explicit
discard and a fresh reopen with access. Both version floors are enforced
by refusing a v1 launch at the end of each boot.

For each result run the same isolated host harness as for apps, selecting
only conversations::replay::replay_routes with the same test options and
RAR_ROUTE_REPLAY in place of RAR_TEST_REPLAY. Use the SOURCE line, JOB,
22 RASTER lines (12 and 10), two MODEL and two DAMAGE lines. The harness
checks FNV-1a arithmetic, callback order, counters, returned text, fresh
open, grants, storage state and retained drawing before publishing its
results. Keep different challenge pairs in separate records. Tests in
tests.py independently constrain the launcher frames, capture budget,
profile selection and Rust fixture.

### Orientation and long sessions

The cards_arm64 and cards_x64 profiles share the offline apps devices,
limits and two-boot storage contract. Select F or O on the first boot,
f or o on the second. The pinned postcards.py supplies 529 then 34
bounded packets, 14 then 8 fixed captures including return to Notes.
The only variable data in these packets is the public challenge. Require
the first 96 prompts of each boot to be RAR-LAB:NEXT and later prompts
to be exactly one greater-than sign. The receiver may consume only the
next scripted event. The script cannot exceed 576 prompts per boot.
No extra monitor command or disk can be selected.

Three old events arrive during the first boot. A short keyboard packet
at generation 257, a long pointer activation and a short keyboard packet
at generation 513 must all fail to advance the sequence. Require the
first 256 states plus a truncation marker in the serial preview. The
model digest still covers every presentation, including selection,
orientation-specific labels, layout sizing and confirmation results.
Both boots must reject installation of the superseded Postcard release.

Use the apps host replay procedure with RAR_POSTCARD_REPLAY and the exact
test conversations::replay::replay_postcards. Keep the SOURCE and JOB
lines followed by 22 RASTER, two MODEL and two DAMAGE lines in observed
order. tests/compat/postcards.rs checks against independently specified
text, selection endpoints, callbacks, version-specific indicators, grant
state and save outcomes. The host recomputes every frame with full and
retained rendering. tests.py bounds the capture bytes below 19 MiB,
within the common 20 MiB total output ceiling.

### Independent sender and recipient decisions

The reviewed paired profiles at 53c57d6444c3de913a9e0c2bc30f98ba68fef8a7
use the closed pair above. Run each profile with both sender ISAs, keeping
each source, controller digest and challenge in its own run directory.

| Name | Test action |
| --- | --- |
| pair | Accept at both ends and accept the authenticated copy proposal |
| decline | Decline the authenticated proposal |
| unpaired | Use unrelated pairing secrets |
| silent | Withhold all network datagrams |
| offline | Refuse before networking |
| localtimeout | Withhold the first local decisions |
| offertimeout | Receive the encrypted proposal and leave it unanswered |
| lostreceipt | Stop forwarding after the durable receiver commit |

The first two guests run concurrently inside a single launch sandbox.
The third mounts the receiver journal without a network device. The
controller also checks for leftover datagrams after retirement. Keep the
unmodified launch output, serial data, measurements and VM screenshots.
Never supply pairing keys, disk paths or external endpoints.

To check the scenes use the isolated host build container with core, sdk
and services from the source revision and tools/rar-lab/adaptive/nearby.rs
from the reviewed controller. Verify this last file against its Git blob.
Build the host reference with rustc, edition 2024, -D warnings, optimization
level 1 and both debug assertions and overflow checks enabled. Give it
one argument containing up to 32 space-separated jobs. Each job is the
scenario, a comma and its eight lowercase hex sender nonce. Copy that
job's JOB and IMAGE lines in order into reference.txt, after a SOURCE
line containing the full source revision and a RENDERER line containing
the SHA-256 of nearby.rs. Use a single space between fields and LF line
endings. Each job has four through nine images. The reference chooses
the expected scenes independently of guest state. The post-run audit
checks them against full QMP RGB readback, the signed-off launcher,
both reproducible build pairs and the exact network and disk outcomes.

### Separately linked native client

The clients profile extends the three-boot removal scenario. Use a
reviewed pin that includes this profile and run it on both boards. It
adds no device or network. The first and third boots use the combined
workspace and the middle boot omits the compatibility worker. All three
include the same Calculator executable for that board. Build both images
twice. The combined shell uses size optimization to stay within its
existing two MiB reservation. Both workers use level 2 throughout.

Check the 60 fixed events in tests/compat/clients.hex with the host
tests for tests/compat/portal.rs built with --cfg rar_pad. Follow the
removal replay procedure with RAR_REMOVAL_REPLAY set to the opposite CPU
and the second nonce. The reference has 33 lines including SOURCE and
JOB, 24 images, two model and two area records and three document trees.
Never pass the challenge or a result obtained from one VM to a later
guest. The native-only user script supplies a five-digit operand derived
from its own challenge. The last guest reads the resulting number from
its disk. The final eight MiB synthetic disk has the usual two volumes.

After each event loop, one controller acknowledgement requests the
separate client's terminal display isolation check. Verify its death,
dead channel, continued workspace, stack samples and round-trip timings.
Use audit.py to compare all 24 scanouts for each board and check the
repeated client executable digest even as its task number changes.

### Pocket card sharing

The send_arm64 and send_x64 profiles use the same two-boot application
lab, one source CPU each. Select a reviewed controller containing sends.py.
Modes Q and q select ARM64, Z and z select x86-64. The controller uses
two fresh challenges and 32 then 23 fixed frames. Compare the generated
fixture to tests/compat/sends.hex. The guest reports one stale packet
and 31 accepted inputs in the first boot and 23 accepted in the second.
Check the signed revision floor, separate copies in native storage and
a return after worker isolation in each boot.

Run conversations::replay::replay_sends using the apps host reference
procedure with RAR_SEND_REPLAY. Give the CPU name (arm64 or x64), first
nonce and second nonce as one comma-separated job. Keep SOURCE, JOB,
13 then nine RASTER lines and a MODEL and DAMAGE for each boot in output
order. Require all 28 lines in reference.txt. The independent audit must
compare the actual screen bytes and model and area summaries each time.
Starting with the reviewed 70e5c20 launcher the shell uses size
optimization for every compatibility profile. The optional executable
continues to use optimization level 2.

### Docked keyboard and mouse

Use the separately reviewed seat profile from one matching launcher
revision. It enables rar_seat only. ARM64 adds one virtio-keyboard-device
and one virtio-mouse-device after the existing block device. q35 uses
the built-in i8042. Do not attach host devices or change the display
backend. Both images boot offline twice on one disposable data disk.

Mode M starts in Notes and uses touch to place the caret and type Desk
and a space. On dock, poll the devices at 100 Hz during twelve idle
intervals. Use only the controller's fixed QMP events for desktop input.
The 72 report observations cover both Shift keys, Backspace, arrows,
selection, Tab, Escape, a six-key-event burst and a text challenge
derived separately from the startup nonce. The pointer moves 264 pixels
right and 176 up to Save. Cancel by moving away, return, click once, type
an exclamation mark and undock with a press still held. Confirm the gate
has retired. Resume touch input, wait for the automatic save and verify
the third committed generation. Mode m starts a new read-only reader.
No desktop inputs or first-boot challenge travel to that guest.

The reviewed seat.py generates the physical action list independently
of the guest. Test its feedc0de rendering against tests/adaptive/seat.txt.
Compile services/adaptive/lib.rs in the host test container with
--cfg rar_seat and the session replay test settings. Run just
seat::keyboard_and_mouse_replay with uncaptured output, setting
RAR_SEAT_REPLAY to one through eight comma-separated first nonces.
For each reference.txt keep SOURCE and the full revision followed by
DESKTOP and the nonce, RASTER 0 through 10, SNAPSHOT, RASTER 11 and
PAINTED 41. Use single spaces and LF. Capture hashes use complete P6
bytes, including the header. Require all twelve views, the two snapshot
hashes, unchanged reader disk, event counts and timing bounds in the
offline audit. Time from the successful input poll through presentation
is distinct from wall time and time waiting for device reports.

### One location reading

The look_arm64 and look_x64 profiles use the same two-boot offline
application VM as the card tests. Use a reviewed controller containing
look.py. Modes C and c select the ARM64 package CPU, S and s select x64.
The fresh challenge on boot one determines reported accuracy in metres
(8 plus the unsigned nonce modulo 290), with a fixed synthetic position.
Boot two reopens the same installation with an unavailable provider.
No host sensor, user coordinates, device or external network is involved.

Compare look_fixture() with tests/compat/look.hex. Forty input packets
include one stale confirmation and 39 accepted actions on boot one. All
20 packets are accepted on boot two. Require a view-only launch for each
route, one closed worker and native return per boot. The decision sheet
requires explicit confirmation even after clicking an accuracy twice.
Dock and density changes reset the choice. Use the host apps procedure
with RAR_LOOK_REPLAY and conversations::replay::replay_look. Keep the
SOURCE and JOB, 13 and nine RASTER entries, and a MODEL and DAMAGE per
boot. The reference checks each permission choice, display result and
retired access before submitting 28 lines to the independent verifier.

### Notes to a paired device after removing the app runtime

See the [four-boot contract](../../../docs/interfaces/notes-nearby-v0.md).
Run forward, refuse and withdraw once per source board. Each uses three
different images built twice on the same source commit. The two native
boards have opposite ISAs. The offline writer adds the optional app task
and selects the package CPU opposite to its board. A controller may omit
only trailing zeros of the 16 MiB x86 test ESP in transit. Restore the
exact size and verify all three complete hashes before any VM start.
The aggregate launcher input remains below 20 MiB. This path never
ships a compressed filesystem, disk key or file selected by the guest.

1. Run the existing first outgoing-text episode without an adapter.
   Compare the draft, decision, receipt, first opened note and native
   return, plus the complete state and damage summaries.
2. Wait for the writer process to exit. Reuse only its authenticated
   synthetic disk on the sender. The sender reads the note on a native
   boot and verifies that storage has retired. On withdraw, tap elsewhere.
   Otherwise start Share, reject a stale approval, then confirm. The
   counterpart reviews whether to connect and then whether to save.
   Use the existing private pair relay. Check source-to-recipient TLS
   record boundaries observed by the relay before the final decision
   and after shutdown. These observations cannot date the guest queue.
   On refuse, independently compute the synthetic refusal check from
   the expected note and receiving challenge after both peers cancel.
   The earlier decline profile predates this extra check.
3. Start a cold reader without a NIC on the receiving volume. Verify
   generation 3 and the exact 14 bytes on forward or generation 2 and
   no entry on the other paths. Both the sender disk across native use
   and the receiver disk across readback must remain byte identical.

The host reference uses the matched source and the reviewed forward.rs
from the launcher. Compile it in the isolated build phase just as for
nearby.rs. Its job is the scenario and the writer challenge separated
by a comma. Preserve SOURCE, RENDERER, JOB and all IMAGE lines. Append
a second SOURCE and the first-boot comparison from replay_sends using
RAR_SEND_REPLAY. The job is the opposite package CPU (arm64 or x64), the
writer token and the receiver token. The latter is only a placeholder
for the unused second-boot replay. Preserve JOB, the five named RASTER
entries above, MODEL and DAMAGE for boot one. No additional action
can be supplied on the command line. Save this combined record in
reference.txt before running the offline audit. All references together
fit within 4096 bytes. Only the first guest is given the writer token.

### A compiled checklist with two presentations

Use pack_arm64 and pack_x64 on each board. These are two-boot offline
application profiles on the same bounded devices as look_arm64. The
controller supplies ASCII 1 then 2 for ARM64 application code, 3 then 4
for x86-64 code. Both use an independent challenge for each boot. The
gesture generator is packing.py. Check pack_fixture() against
tests/compat/packtrace.hex. Keep the 37 then 34 packets in order. One
stale check on the first boot must not reach the program.

The first guest denies storage and then opens the approved v1. It
checks a row and renames a second row while changing display, scale and
focus. It cancels a discard, saves through the keyboard, cancels another
edit, upgrades, checks the second row and switches to the terminal.
The second guest denies storage again, then opens the original terminal.
It checks an invalid command, updates two rows, quits, reopens the
adapted view and toggles a row by keyboard. The last terminal shows the
same contents. Both boots require the version 2 floor and an explicit
downgrade refusal before the isolation check.

Use the apps host replay method with RAR_PACK_REPLAY and
conversations::replay::replay_packing. Record SOURCE, JOB, 13 then 9
RASTER lines, two MODEL and two DAMAGE lines, 28 lines total. The
[step checks](../../../tests/compat/packing_trace.rs) build the expected
labels, markers, diagnostic, selection and private revisions independently.
The host replays both boots on the same store after changing the session.
The VM must reopen an actual disk in a new process. The audit additionally
checks grant bits, original or lowered execution, exact installed
revisions, presentation counts and every screen digest.

## Typing inside one authorized application

Follow [proposal 0046](../../../docs/proposals/0046-application-input.md)
and the [application input contract](../../../docs/interfaces/application-input-v0.md).
Four additional offline profiles combine the existing optional worker and
input devices. Keep the previous native-only seat exercise unchanged.

| Profile | App CPU | Modes on successive boots | Raw reports | Actions reaching the body |
| --- | --- | --- | --- | --- |
| keys_arm64 | ARM64 | 5, 6 | 53, 81 | 32, 38 |
| keys_x64 | x86-64 | 7, 8 | 53, 81 | 32, 38 |
| type_arm64 | ARM64 | 9, 0 | 40, 48 | 19, 22 |
| type_x64 | x86-64 | Y, y | 40, 48 | 19, 22 |

Each profile uses two boots with a common synthetic volume, independent
challenges and images built twice. Exercise the release in the adapted
view first. Reopen it in the direct view, edit using the hardware path,
resume with touch and verify the last change through adaptation. The
terminal keeps the original command parser. The activity keeps its
original saved preview. Capture eleven screens per boot, including the
return to native Notes. The maximum raw or connector input schedule has
94 steps. Keep the 20 MiB combined output limit.

The launcher uses seat.py for a bounded private QMP submission and
device_apps.py for a closed schedule. Each physical report has its own
barrier. Never send a desktop text or pointer packet over the UART.
Check the scripts against tests/compat/keys.txt and type.txt. The kernel
denies all device operations to the worker. Test those denials again on
each worker receive, including requests during an active dock. The seat
expires after one use. Record the idle ticks, queue peak, ignored reports,
cancelled clicks, storage revisions and processed action timings. The
latency sample spans a successful device poll through scan submission.
It excludes waiting for the host. Use the lower middle sample and nearest
rank p95 in guest ticks.

Use the apps host replay method with --cfg rar_seat, RAR_KEYS_REPLAY or
RAR_TYPE_REPLAY and conversations::replay::replay_keys or replay_type
respectively. Derive each eight-character keyboard challenge from the
first eight hexadecimal digits of SHA-256 of the ASCII prefix `RAR input `
and the eight-character boot token. Require SOURCE, JOB, 22 RASTER, two
MODEL and two DAMAGE lines. The [host oracle](../../../tests/compat/device_trace.rs)
checks the visible fields, layer, focus or selection and revisions. The
offline verifier requires the exact presentation sequence, screen hashes,
metrics and private storage transitions. Retire the input on malformed
reports, loss, a late delivery or an unpainted sequence.
