# Adaptive presentation v0

A program owns its document, revision, editing position, scroll anchor and
selection. The display service owns geometry and style. Input modes and screen
attachments have no authority over files. Application code has no access to
display registers. The trusted workspace compositor owns one bounded scanout.

## Device and input contract

A seat holds the built-in panel and up to three external displays. Mode
dimensions are 240–8192 physical pixels per axis. Logical scale in percent
is 75–300, with a minimum 240 by 240 logical extent. A display ID is positive
and unique. Changes are atomic and carry a strictly increasing generation.
Choose the largest attached external workspace, breaking ties by smallest ID,
or the built-in panel when undocked. Explicit input capabilities are touch,
pointer and keyboard. Removing the last input, the internal screen, or using
an unknown ID is invalid. No automatic application relaunch.

Pointer and touch contacts carry display and generation. Cancel capture when
the active device, scale or input set changes. Ignore obsolete contact endings
and reject coordinates outside the active extent. A key, touch or pointer
action is delivered only when its input is enabled. Choose controls and
content positions from logical geometry and reach. Below 560 logical pixels
wide use a single pane. Otherwise a sidebar and document share the view.
Input coordinates and rendered geometry use the same transform.

For the cloud test, a fixed virtual connector reports a 320×480 touch panel
and a 640×480 external screen with a keyboard and pointer. The foreground
service can request only these two exact scanout widths through operation 11,
which has no general port, register, target address or firmware arguments.
There is one visible virtual output. This does not claim simultaneous
independent multi-monitor presentation or physical USB hotplug.

## State, lifecycle and rendering

The shell owns logical app instances. Stable in-session identity survives
suspension and display change. A dirty editor cannot be closed silently on
a failed save. Read-only and conflicted data must remain distinguishable.
Settings, Notes, Files and Terminal use a single semantic action surface with
keyboard alternatives and accessible names. The renderer consumes immutable
view state, color roles, typography and shape tokens. It may be replaced
without changing app or disk state. Versioned preferences remain reversible.

Only the test connector can generate connection changes. Malformed input is
ignored without reinterpreting it as a different modality. No application
grants derive from the desktop state. Use structured input and state tests
plus guest framebuffer observations to validate the transitions.

## Virtual connector frames

Every frame begins with a type and a positive generation followed by
type-specific data. For generations 1 through 255, use the original
one-byte generation. To represent 256 through 4,294,967,295 set the
type's high bit and use a four-byte little-endian generation immediately
after the type. Reject a long spelling of a small generation. The
payload is unchanged, including the byte count of any text. No frame
exceeds fourteen bytes. Little-endian u16 x and y follow T (touch click) or P
(pointer move). A length byte and 1–8 UTF-8 bytes follow I (touch keyboard
commit) or K (keyboard commit). D takes the attached ID, u16 width and height,
and input mask. U takes the departing ID and input mask. S finishes the
session. Only the exact virtual devices described above are accepted. Each
bounded frame is requested explicitly. Timeout, invalid text, trailing input
or an unknown opcode terminates the exchange. Stale input cannot target a
new display. Retire a connection on generation exhaustion. Never truncate
a generation, reuse it after a mode change or restart a leased session
at the same generation.

Input focus is a semantic action or a text destination. An unavailable
control must refuse activation after a layout change. Selection, caret and
top-of-view are byte offsets on UTF-8 boundaries. Hit testing and wrapping
share advances, including combining sequences. Scrolling moves by visual
rows. The editor is read-only while its document is in trash, including
when a parent folder is trashed. Restoring it refreshes the revision.

For longer sessions the same connector also accepts B (pointer click, two
u16 coordinates), C (one decoded physical key) and Z (one scale percentage).
The scale is 100, 110 or 125 on the active virtual display. C values 1–9
are Enter, Escape, Tab, reverse Tab, Backspace, Undo, Redo, Save and New.
Values 10–17 move left, right, up, down, home, end, page up or page down.
Values 18 and 19 are forward delete and command recall. Values 31–34 are
keyboard shortcuts for Notes, Files, Terminal and Settings. All key events
require the live keyboard. Click activation requires press and release of
the same control with the same generation. Dropping, suspending or changing
the target cancels any in-flight activation. S saves pending edits before
the session stops. A failed operation does not authorize an alternative action.

J opens an editable synthetic workspace and requests frames until shutdown.
A uses the same disk in a separate guest to check the persisted documents
and settings. These lab modes cannot transfer arbitrary host files. Screen
inspection is through the existing private QMP readback only.

## Retained presentation

Use one private pixel buffer per visible seat. Any change in
display epoch, geometry, theme, phase, owner or route invalidates the
prior surface. On an application transition require a full, opaque frame
before delegation of another input. A cursor move damages the previous
and current cursor extents. The application may update only its own
viewport. RAR chrome, controls and the notification overlay are trusted
layers. Overdraw can be omitted within an area covered by an opaque
foreground. For an untrusted app, consult the current permission even
if the final damage set is empty.

Each refresh must give the same pixels as a fresh composition. On error
invalidate the retained frame. If authority changes during painting,
discard the damage and compose the safe replacement over the entire
screen before scanout. Never use a content hash as permission to omit an
update. When sampling a logical bitmap, include all filter neighbors at
the edge of a damaged region.

Record logical pixel areas passed to the presenter and distinguish full
redraws, incremental redraws and unchanged views. Compare to a full repaint
of the same event sequence. Time measurements include the physical scanout.

### Selection damage

When only a text selection moves inside an active, unchanged field,
the compositor may reuse the rest of the viewport. Require the same
seat, layout preferences, app invocation, service epoch, displayed
controls and vertical scroll. Bind the retained cursor by field number
and byte offsets only. Resolve both sets of offsets against the same
currently authorized text, using the same cluster boundaries, clipping
and display density as the painter. A horizontal scroll moves every
glyph inside the field. If the origin stays fixed, update the changed
selection interval and both caret extents. A reveal that changes the
vertical scroll still invalidates the viewport. A local selection cannot
ask an app to run, cause a write or bypass a permission check.

## Display density

The 100, 110 and 125 percent modes use logical cells for placement,
wrapping, accessibility and actions. Compose the native surfaces and
optional UI directly into one physical-resolution buffer. Rasterize the
glyph outlines at device density. Keep logical advances so character
indices, control targets and line breaks do not depend on glyph caching.
The display backend receives physical pixels only. The same software
renderer can still paint a one-to-one logical image for comparison.

Map half-open rectangles by rounding each edge upward after scaling.
Clamp the final edge to the physical dimension. Assign a partial final
column or row to the last logical pixel, exactly as input does. Handle
both press and release through the seat's coordinate transform.
Neighboring rectangles must partition the target without overlap or
a gap. The renderer, clip, damage presenter and full reference use
this convention. Restrict all physical writes to a checked stride and
height. Changing scale invalidates the entire previous frame. Keep the
bounded bilinear sampler as a reference for the earlier bitmap path.

## Touch text entry

Use one set of semantic key targets and one RAR painter for the native
workspace and optional app fields. Expose the character, action,
selected state and accessible name independently of drawing. The bottom
row keeps dismissal, layout selection, comma, space, period and the
primary action within reach. Provide digits, letters, punctuation and
a small accent page. The virtual connector can still commit other
supported Unicode text. These pages are provisional and replaceable
separately from application input or storage.

Focus belongs to the active text recipient. A key affects at most one
recipient. Never carry a shift state or character page across application
switch, suspension, dismissal or loss of touch. The keyboard has no
clipboard, stored history, prediction or network access. Never store
an app draft in the native Notes editor or the Terminal history.

Compact Notes and the desktop sidebar both offer New note. Complete the
current note save before creating another. Files can create a note in
the current directory. Dismissed keyboards can be reopened from a name
field or the native terminal prompt. Back with a keyboard dismisses
entry first. Normal letter and symbol taps may reuse note edit damage.
Changing a key label requires repainting the keyboard too.

In the separately compiled interruption check, D and V select the
writer and fresh reader at the initial private profile selection. They
are distinct from a connector frame's first byte. Each guest waits
for one fixed acknowledgement after presenting its status for inspection.

The optional app lab journey can type every hexadecimal challenge byte
using real touch-key coordinates. It also covers the accents page, a
switch to a physical keyboard during entry, scaled touch targets and
direct-path line submission. The trace identifies parameterized taps
by challenge byte offset. A host replay resolves the placeholders through
the semantic keys. A separate controller supplies physical coordinates.
Scaled screendumps must match the physical scanout, including edge pixels.

All input fields use the editor's documented cluster boundaries when
erasing text. The filename dialog and keyboard both disable Done and
present a shared reason for an empty, invalid or occupied destination.
Creation and rename still verify the destination at mutation time.

## Native lists and long text

Stop forward scrolling on the last visible page. Expose the same state
to touch and keyboard users. Files must not enable copy, rename or trash
for an off-screen target. Recompute the visible list and command targets
after a resize, trash, restore or move. The stored scroll position may
survive a switch to a larger viewport. Terminal output and Notes share
the same wrapping and visual-row navigation. Starting a new command
resets the output position. The recall action may fill an empty command
line and never silently replaces a draft. Recall never executes a command.

Files scrolls to a new copy or folder. Copy generates an unoccupied
destination within the filename byte limit, shortening only the proposed
name at cluster boundaries. The source name and contents stay unchanged.
Terminal directory and trash listings cover the full tree limit. For a
larger text file, cat borrows the checked contents by document ID and
revision on each presentation. If that version becomes unavailable it
shows a prompt to repeat the command. It never substitutes newer data.

## Native gestures

The single-action tap and click frames remain available. For a continuous
gesture use G, the current generation, the device
(1 touch or 2 pointer), slot (0–9 touch or 0 pointer), phase (0 down,
1 move, 2 up, 3 cancel), then x and y as two little-endian u16 values
in physical pixels. The connector rejects unknown fields, extra bytes
and coordinates outside that device's lab maximum. The active seat
additionally checks enrollment, display, bounds, generation and contact
order. Only native pages dispatch a control from these raw frames. The
optional shell may use a drag for local selection or scrolling within a
live app as described in [adaptation](adaptation-v0.md#inline-editing).
Raw frames cannot grant
an application access, authorize a package or be replayed across
an account or display transition.

Press and release on the same control to activate it. A drag, a contact
leaving a target, or another action that changes the content cancels the
pending tap. A vertical touch drag scrolls wrapped rows in Notes and
Terminal, and whole items in Files. Stop at the first or final page and
use the same limits as the page controls. A pointer drag, horizontal
finger drag or touch hold in Notes selects text. Keep the last completed
selection or scroll on cancellation and never edit content on movement.
A still finger held for 40 ticks selects the word or space under it.
Use the editor's cluster boundaries. A keyboard can extend the selection
with codes 21–26 in the same direction order as 10–15. Code 27 selects
all note text. Keyboard navigation still requires an active keyboard.

When a range is active, place Cut, Copy, Paste, Select all and Done in
the Notes header. After a cut or copy, tap a location and use Paste next
to the title. End a selection without changing content with Done. Do not
enable unavailable operations. Physical keyboard codes 28, 29 and 30 are
Cut, Copy and Paste when the active editor owns focus. The trusted
optional library and foreign programs cannot access the copied bytes.
See [native document history](adaptive-documents-v0.md).

## Finite input and diagnostics

The live native and optional lab sessions accept frames even in quiet
mode. They print RAR-LAB:NEXT for the first 96 input requests and a single
greater-than sign and newline for the next 480. Further requests do not
print a prompt. This leaves 480 bytes for repeated open or refusal reports
and at least 1408 bytes for fixed startup, settlement and shutdown output
within the unchanged 4096-byte kernel limit. Diagnostic exhaustion stops
printing. Missing serial evidence still fails verification.

An idle session has no inter-frame timeout. Once the first byte arrives,
a packet has 500 ticks to complete. Invalid or incomplete framing ends
input for this boot. Never guess a new frame boundary. Keep authorized
native autosave running. The optional view hides the private surface and
keeps the original lease deadline in force. No partial input can submit
a line or save an app. Reserve the final representable sequence for a
clean Stop only. If further user action would be needed, end input in
the same way. Never display a new prompt with no possible valid reply.

The optional output path compares the physical stride before and after
each event, including refusals and failed application callbacks. Scrub
the full shared display span before switching widths. Invalidate the old
damage record and compose the next surface completely at the new stride.
A failed dispatch can never leave a compact image on a wide scanout.
