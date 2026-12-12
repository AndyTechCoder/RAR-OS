# Application adaptation v0

Private application runtime workstream. Follows the [optional-runtime
proposal](../proposals/0043-optional-runtime.md), the independent format
requirements and [M7 service rules](mobile-v0.md).

## Source selection

Use the verified native handler when available. Resolve an authenticated
Android or Linux install by original identity and generation. Validate
source, declared capabilities, selected application ABI and the complete
execution profile before involving the adaptation service. An explicitly
refused launch stays refused. Missing API authority is reported identically
within either supported execution path. A valid source may be opened
directly under owner policy.

An automatic launch first considers a pure RAR transform. Translate
instructions, method and operation descriptors, widget and event semantics
to a bounded execution plan. No service call, user-visible result,
callback or speculative write during planning. Preserve the source. A
versioned cache may accelerate a subsequent dispatch only for an exact
source, translator, policy, device and presentation schema match.

Only a verified, directly supported construct for which the transform
lacks a semantic equivalent may select direct interpretation. Every
other error stops the operation. In particular denial, invalid code,
expiry, loss of permission, refused signature, ambiguous commit or
resource exhaustion are terminal. Freeze selection before the first
application instruction. No recovery path replays an input or retries a
side effect using a different runtime. A direct app uses the identical
principal, storage, CPU bounds and service grant checks.

## UI and services

The compatibility backend describes a tree of controls, visible content,
logical roles, selection, focus, enabled state and actions. A direct widget
surface preserves its own supported layout and behavior. An adapted
surface uses native semantics, style and scale. Service and application
logic contain no RAR colors, corners or physical display addresses.
Hit testing uses the actual rendered geometry at the current epoch.
Reject stale events on resize or lifecycle transition. A new painter can
consume the same model without reinterpreting application code.

Android uses activity, view, callback, preference, permission, provider
and notification semantics. Linux uses its own process ABI and scoped
descriptors, including terminal and separately implemented graphics
surfaces. A text write alone does not request a mobile grant. Dispatch
mobile requests through the current RAR foreground session. Device
authority, network endpoints, local account identifiers and external
service credentials are unavailable to the interpreted program.

## State and upgrades

Use an independent versioned storage snapshot under each origin, signer,
app name and local account. Carry only approved records into a strictly
newer authenticated version. Consent for a removed right cannot revive.
Keep the latest stable state and old source intact on pre-commit failure.
Retire old calls and action handles during activation. Unknown commit
status requires reopening storage. An uninstaller removes the worker and
code independently of the owner's data. Native work must continue when
no compatibility component is present.

Compare direct and adapted runs with the same starting state and user
events in isolated copies. Require identical document effects, grant
decisions and lifecycle results, including after fresh process launch.
Check deliberate unsupported transformation, missing authority, corrupted
packages, changed signatures and version rollback. Record screen captures,
source digest, execution route, architecture and measured costs at compact
and wide sizes. Track absolute guest tick resolution separately from
host reference performance.

## Private storage and calls

Tag a release with origin, SHA-256 of the signer certificate, normalized
package ID, version, exact input digest, CPU, signed rights request and
selected execution route. Derive its service principal using the M7
application identity domain. Select a new invocation counter on every
activation. Exchange only this temporary counter with the service worker.
Never give it an account identifier or an authentication secret.

One app has up to four flat files of at most 4096 bytes each. Names are
one to 48 ASCII alphanumerics, dots, underscores or hyphens. No leading
dots. Their canonical transfer record is LE16 count followed in slot
order by a byte name length, LE16 content length, name and payload.
Names must be unique. Empty files are distinct from absent files. Reject
trailing or incomplete bytes. Include the whole validated snapshot in a
commit request with its exact preceding revision. Publishing a new version
does not commit a later file edit. Require the next revision in the receipt.
A lost or malformed receipt invalidates further writes for that launch.
Keep owner and publisher binding, version floor, revision and digest in
the trusted encrypted store. No access to another app's filenames.

The shell opens scoped data only for a currently authorized release.
The interpreter can request a permission check, a storage commit, an
approximate or precise fix, or a notification with a nonzero ID. Each
request uses its invocation counter. Denial returns to the application
according to its originating API. Losing the current principal, storage
uncertainty or expiry of the invocation terminates further dispatch.
A grant check does not replace using the service ticket at the broker.

## Activity plan and input

The current lowering pass emits up to 2048 checked operations per launch.
Fuse a method call and its immediate result, pre-resolve the exact platform
operation, and map branch targets to instruction indices. Direct execution
decodes the original words at each step. Budget the same number of original
instructions before any effect, including a fused result and the software
CPU cost of a JNI invocation. Use at most 16 frames, 80 live objects,
32768 instructions per dispatch, 8192 events and 2 million instructions
per launch. No plan or grant cache survives an installation change.

A view tree contains at most twelve nodes in parent-before-child order.
A column, row, label, button, text editor or progress indicator has a
stable control ID independent of its object reference. Present visible
text, hint, scale, state and action semantics. Do not consume a keystroke
or pointer action for a hidden, disabled or detached control. Check the
foreground phase, invocation and epoch for each input. Resize, user
navigation, loss of focus and content-view replacement advance the epoch.
The progress widget needs original rendering in this transform version.

Activity preferences use an opaque filename derived from the activity
descriptor inside the app's private scope. A RARPREF0 record starts with
that eight-byte ASCII marker and a u8 pair count (maximum sixteen).
For each pair in strictly ascending UTF-8 key order, store key length u8,
key up to 64 bytes, a tag byte and value. Tag 1 is a little-endian i32.
Tag 2 is a little-endian u16 byte length and up to 384 bytes of UTF-8.
Require exact length and well-formed text. An application branch may
observe a refused commit as false. An ambiguous commit ends execution.

## Trusted catalog and installation transaction

Resolve a trusted native application first. The shell alone approves an
exact alternative from its catalog of signed measurements. A pending choice
is single-use, bound to an account and a route. Require the complete release
to agree with the verified worker report before any install. No foreign
input can supply the selected publisher, user, grant ceiling or expiry.
Keep active mobile tickets in the trusted service. The worker sees only
its invocation, available rights, revision and any authorized data.

Use a dedicated application store in the private synthetic volume. This
tree is never mounted in native Files or exposed as a shared directory.
An active broker supplies a storage key derived from its account and M7
application identity. The 32-byte key uses SHA-256 with a distinct domain
and never crosses the service boundary. Encrypt and authenticate the tree
using the existing volume protocol. Within it require canonical RARAPP00
records with this little-endian layout.

| Offset | Contents |
| --- | --- |
| 0 | Eight bytes RARAPP00 |
| 8 | 32-byte storage key |
| 40 | 32-byte M7 package digest |
| 72 | 32-byte signed source measurement |
| 104 | u32 version, u16 requested rights, u8 origin, zero byte |
| 112 | Positive u64 revision |
| 120 | u32 payload length and four zero bytes |
| 128 | Canonical private snapshot, no trailing bytes |

An Android package may select a different contained ABI at another launch.
The release check always binds the selected CPU. The Linux digest already
binds CPU, and the statement binds the same immutable executable to the
publisher, version, rights and name. A committed version may reopen only
with the same source measurement and rights. Refuse a lower version.
The store compares the prior complete record digest on every publication.
A known precommit failure leaves the prior durable record intact. During
a live upgrade the shell first retires the old execution context. If the
upgrade fails it revokes that invocation and requires a fresh launch.
After an ambiguous result stop, lock and require a fresh authenticated
mount. An externally rolled back disk needs a hardware counter in a
future profile. Neither this format nor its public lab key provides one.

For live activation stage a strictly newer verified release of the same
package and account with an explicit subset of the old consent. Commit
the new release floor and data first. Then retire the old actor and rebind
still valid tickets through the M7 broker. Issue a new invocation, cancel
pending work and invalidate every old action, grant and storage receipt.
An unexpected failure after the commit locks the broker. A new user grant
requires a distinct approved launch. Restarting a process or a machine
never revives a mobile ticket. Removing the runtime leaves the private
store inert and the standard native profile independent.

## Time, focus and work limits

Reserve each invocation number from the trusted workspace's boot-lifetime
counter. A slot cannot restart, so remounting storage or replacing the
catalog cannot reset this counter. Exhaustion refuses installation.
Tick expiry discards idle grants and outstanding consent requests. Read trusted ticks
at dispatch and again after storage returns. If an acknowledged disk write
outlasts consent, keep the durable state and suppress the application
receipt. Do not retry it.

The trusted shell removes focus before pause, stop or shutdown. A
background lease can deliver lifecycle calls and perform authorized private
cleanup. The display, mobile capabilities and notification delivery remain
inaccessible until the shell itself restores focus. A worker lifecycle
transition can further restrict its own callbacks. A program that exits
within one pump releases its descriptors, registers and software memory
immediately. Hold the presentation lease until the final private snapshot
is accepted or discarded. Lock, expiry and actor change invalidate it.

Charge work on both routes before performing an effect. Limit initial
startup and each subsequent Android event to 256 framework dispatches,
eight native calls and 4 MiB of native memory traffic. The invocation
ceilings are 65536 dispatches, 512 calls and 128 MiB. Reserve three times
the image and stack span for initialization, copies and disposal. Up to
two durable writes per callback or Linux pump and 512 per invocation.
The shell also caps a single exchange at two writes across all worker
pumps, including startup or an entire input action.
An exhausted budget disposes the session and never repeats an effect.
The signed jniloop, commitloop and afterpause samples exercise this policy.

## Presentation contract

System chrome belongs to the trusted shell. A signed item's display name,
icon and delivery route come from the selected catalog entry. App labels,
input, output and artwork are confined to its content area. The presentation
client can substitute another style without changing a plan, app, storage
record or service. Both routes expose the same semantic controls. A direct
surface uses the original grouping, text sizes, edit and button geometry,
including progress indicators. The adapted painter uses the native theme,
type roles, spacing, focus indicator and optional catalog art. Rendering
and hit testing consume one checked layout with parent visibility, scrolling
and clipping. No hit test is authorized without the displayed invocation
and epoch. Content replacement, focus transitions, resize and successful
events retire the old input coordinates.

The default Linux text route displays bounded, inert text. Keep stdout and
stderr separate. No terminal escape or text sequence can invoke the shell.
Only the [two registered Packing List releases](packing-list-v0.md) have
a RAR checklist adapter. Require the exact signed version, execution plan,
pending operation and complete, checked document and prompt before rendering
its controls. Any mismatch retires the view. The original execution path
always retains its terminal. Use integer sampling for the 128 by 80
framebuffer. Preserve the original picture,
discard the high X byte and clip all writes to the window. The shell
can revoke focus or close the app independently of its content. Exiting
the optional profile leaves no framebuffer or service access in the worker.

## Native launch and input

The optional workspace offers a fifth dock target, Apps. Its launcher lists
the four native applications first. Native selection never needs a worker
request or a private-record read. Every other selection opens a trusted
access sheet with the catalog title, source family, route and individual
permissions. Private storage starts selected when requested. Other optional
permissions start off. A direct launch is a separate choice. Scope limits
are ten minutes and at most 64 operations per mobile capability. A running
Trail log may offer a signed update through the route control. Show only
retained capabilities for confirmation. Cancel or expiry never installs it.
A relaunch resolves the current version from the authenticated record
before presenting the proposal. Denial or an unreadable record cannot
trigger a different handler.

Use native connector frames with a positive **presentation sequence**
in the epoch field in the optional lab session. Follow the canonical
[connector encoding](adaptive-presentation-v0.md#virtual-connector-frames)
above 255. Keep enough internal precision to consume the final Stop
without wrapping. Retire the input connection when exhausted. The diagnostic
log previews the first 256 page codes and appends a plus sign for longer
runs. The model digest still includes every observed presentation. Each accepted
frame consumes it, including a pointer move or a sheet change. Never wrap.
A rejected replay has no effect. Bind the latest sequence to the real
display epoch and, when visible, the invocation and app epoch checked by
the portal. The shell also invalidates the sequence on an asynchronous
retirement. On resize, use the new display metrics and request a new
picture before honoring input. Pressed controls, pointer, text, scroll,
pause, resume, back, close, keyboard focus and authorization belong to the
native input path. Terminal input is a bounded unsubmitted line until the
send action. Pause removes app content. An expired presentation is erased
and returns to the library. Losing the optional service cannot revoke
native application access.

## Touch entry and trusted navigation

Only a live application text control or an input-ready terminal may
request the native keyboard through a user tap. The control must be
enabled and visible in the current layout. Reflow the application
viewport above the keyboard and retain the separate trusted identity
and navigation controls. Reveal the focused field and recompute input
bounds. The shell handles the keyboard before app hit testing. One
gesture cannot activate both surfaces.

Replace an activity field only through a current, focused control.
Backspace removes one supported text cluster. Done and the first Back
dismiss the keyboard without activating an application button. A
terminal line remains a local draft until explicit submission. Send
commits a single line to standard input. Docking dismisses the keyboard
and preserves both kinds of text. Loss of presentation authority hides
entry and invalidates further actions on the old view. Never submit a
line or save an activity on dismissal, retirement or permission loss.

Navigation uses Pause while work is running and Resume when it is hidden.
A terminal exit code or signal changes this control to Done. It closes
the completed invocation. The terminal field is inert on a finished task.

## Inspect and stop an app

The RAR header opens a trusted access panel. It identifies the running
item, source platform, application CPU, signed version, route, profile
and approved scopes. These are authorization limits. A listed scope
does not promise an available provider or a remaining operation.
Information comes from the verified selection and accepted consent.
The app cannot draw this sheet or handle its taps, text or keys.

An explicit Back returns to the previous view with the draft intact.
Do not submit text, call an application button or reset the lease.
The panel also offers End access, with a warning about lost edits.
Close authority before requesting bounded worker quiescence. Do not
call the application's finish handler or retry a save. Clear the draft,
view, entry focus, notice and old commands. Expiry still closes an
application while the panel is open. Also support a paused application
and a display change with the panel open.

Connector key 20 opens App profiles in the optional library or app
information in the optional window. The native input path has no such
action. The keyboard can navigate both sheets with Tab, reverse Tab,
Enter and Escape. Touch and pointer activation use the same bounds.

A change to the broker session also invalidates native or error-page
input. Keep the shared native draft and current page. Advance the
sequence and request a fresh paint before accepting the next input.
A notice belongs to its application surface. Leave it queued with the
broker during a trusted decision, including through a resize. Check
delivery again on return. Never layer an app notice over consent or
access controls. A tap dismissing a notice cannot activate a button
under it.

## Launcher expansion

Keep the native shortcuts first at every scale, with an explicit control
to switch between the featured list and the complete app grid. The
narrowest compact height can show fewer featured rows. Keep every
published app reachable by touch and keyboard from both display classes.
Switching views retires the old input sequence and requires fresh pixels.
Preserve the view when returning from the selected app. Reset the view
on an account change.

Private catalog entries 13 and 14 are Sum and its signed revision 2.
These are VIEW-only Linux ABI applications. Neither a second revision
nor the optional CPU plan grants private storage, process creation,
location, notices or a network endpoint. The registered revision and
signer must match the worker's independent admission for the selected ISA.
Changing the version uses the same explicit review, quiescence and
rollback protection as an Android update. Disallow an update with an
unsubmitted console line.

## Removal and authenticated reattachment

The lab supervisor selects either the native-only boot artifact or the
artifact containing the separate application worker. It never edits a
boot image or the running executable. Both choices must be independently
reproducible. A trusted shutdown at an idle optional service locks the
session, then sends message tag 19 with no payload from shell to worker.
Accept it only at the top-level service loop. It is not an application
command. Reject removal during a live call. The idle worker replies
with tag 20 (ready) and waits for tag 21 (release) before exiting.
Both messages have empty payloads and use the next exact turn, so exit
cannot clear a queued reply before the supervisor consumes it. Time out
a missing reply on the existing supervisor deadline. Fail closed on a
wrong turn, wrong message, disconnect or failed send. Do not unlock,
replay or offer another launch on this channel.
Require kernel retirement, dead queues and a cleared exchange before
returning to native Notes. Keep the deliberate isolation fault as a
different test.

Start the same board from the native-only artifact on the same synthetic
medium. Its measured user image inventory must contain no optional
runtime, it must have no live task 4, and the native volume service can
address only Documents. A private continuation command mounts two
healthy authenticated generations, reads the highest transaction, and
resumes monotonic writes through the existing durability gate. Do not
provision an empty volume, import any foreign data, initialize an
application key or retry after an uncertain response. Require a durable
edit through the ordinary Notes UI. Compare the two disjoint application
areas before and after this boot byte for byte.

On a third boot select the original authenticated optional image again.
The native document tree must exactly match the intervening edit.
Recheck the same signed package, version floor and private progress
without reviving any previous grant. Require fresh consent for the
new invocation, reject the retired version and leave location disabled
until separately granted. This is removal by boot configuration in the
disposable lab. Persistent firmware slot choice and media erasure are
separate product features.

## Editing across an activity result

See the [activity contract](activity-result-v0.md) and
[private channel](runtime-isolation-v0.md). Keep both engines behind
the same touch, keyboard, focus, lifecycle and action validation. Do
not mix a suspended screen's controls with the active surface. A
display change rebuilds the layout from the current trusted model.
Hardware Back first dismisses the software keyboard. It reaches the
app only on a subsequent action.

A presented update is an explicit request to end the current invocation
and activate the successor. Keep the action unavailable while a detail
is open or the signed editor has an uncommitted change. The registered
Waypoints app has one field on each screen. The launch value on its
home screen and subsequent home values with a new storage receipt
define its durable state. A return, a denied save or a layout change
alone does not make a new destination durable. Stop using the snapshot
when the invocation ends. Recheck the foreground lease on activation
and never infer a grant from a label, counter or callback. Resolve the
installed version from the authenticated profile on later opens.

### Registered editor checks

The trusted catalog can attach a small validator to an exact reviewed
release. For the three Waypoints releases, bind the launch text to the
RAR private store returned in the lease. No files means an empty draft.
The only other representation is one file in the Home preference namespace.
The bytes are RARPREF0, one entry, a four-byte key named stop, string tag 2,
a little-endian u16 byte count and the exact visible UTF-8. The RAR name
is prefs- followed by the first 20 SHA-256 bytes in lowercase hex over
the activity preference domain and Home descriptor. The verifier never
reads executable formats or accesses another package or namespace.

Accept a single change only during activation of the current Home save
button. Check the candidate and the previously displayed text before
writing. Require the same destination and a successful receipt before
advancing the checkpoint. Expiry, denial, forged content or an ambiguous
reply cannot establish a new checkpoint. Validate one outstanding request
37 per child and require matching callback order, result, counter and
field values on return. Reject a changed previous screen, callback on
resize or unsolicited write even when the framing is valid.

The trusted navigation bar identifies an unsaved destination independently
of application labels or upgrade availability. Closing with a changed
destination asks whether to keep editing or discard the changes.
Returning from a child with Back still cancels that child. Forced
revocation always takes precedence over this confirmation.

### Signed layouts and the Postcard draft

Catalog entries 18 and 19 use [compiled resources](compiled-resources-v0.md)
and the [orientation protocol](runtime-isolation-v0.md#orientation-and-compiled-layout).
The review sheet retains the full application name even where a grid tile
uses a shorter caption. Presentation changes invalidate the previous input
stamp. The model measurement includes the two extent bits in the size word.
Resource changes affect bound text. A status set by an explicit operation,
such as a save receipt, stays unchanged after the display changes.

Postcard binds the save button of the current Home activity to the body
key in its own preference file. Check the package, signed release, current
editor, file name, header, UTF-8 string and commit count. A Waypoints
message with identical field numbers or an identical value cannot name
this file. Request 37 opens a private editor. Cancel retains the parent
draft. A returned value changes the parent without saving. Version 2
requests a busy indicator in that child. Automatic selection uses the
original runtime for the entire application before launch. A resource
failure, invalid signature or service denial cannot cause a retry.

## Card and command-line drafts

Use the same trusted confirmation for an edited Pocket card and an unsent
Journal or Checksum line. Closing, returning to Apps, Back out of an editor
and requesting a normal end of the lab session must preserve a dirty draft
until the person discards it or explicitly saves or submits it. Dismissing
the on-screen keyboard succeeds first. Cancel returns to the same session.
The shell never sends a pending line just to close it. Access revocation,
lease expiry and failed authorization still retire the affected session
immediately. They must not commit a draft.

For the signed Pocket card release keep the last authenticated string
separate from the editable value. The only record is the Home activity
namespace for org.example.card using the format above, with key card.
An absent record has the empty value. Bind write permission to one
activation of the presented Save card button, its exact current value,
the one registered namespace and the current invocation. Require a
durable receipt before showing the saved view. Validate edit and saved
controls on every presentation, including Back, pause and resize.
Denial retains the edit and leaves the durable checkpoint alone.
On the direct and adapted paths a return to the original value clears
the warning. Diagnostic labels from the program cannot clear it.

## Inline editing

The trusted controller owns one selection for the active editable field
or terminal line. Use the native editor's text clusters for movement,
insertion, erasure and hit testing. A selection replaces as one operation.
If the result exceeds 384 UTF-8 bytes in an activity or 511 in the terminal,
keep the entire original text and selection. Both renderers use identical
hit tests. Scroll the text within the control to keep the caret visible.
Restore the same selection across pause, reflow and keyboard dismissal.

Use key codes 10 and 11 for left and right, 14 and 15 for start and end,
and the corresponding shifted codes 21, 22, 25 and 26 to extend selection.
Code 27 selects all. Codes 28 through 30 cut, copy and paste within this
invocation. Never read the native clipboard or take the copy into a new
invocation, profile or update. Backspace uses code 5. Code 18 deletes
forward in an activity. In the terminal preserve its existing EOF meaning
on an empty line only.

An initial touch focuses a field and opens the keyboard. A subsequent
touch in the active field or a pointer click can position the caret.
A raw contact can select text in a focused control or vertically scroll
a control layout. It can never activate an app button, submit data,
open a keyboard or operate a grant sheet. An unrelated event or device
transition ends the capture. Cancellation retains completed changes of
selection or scroll. No presentation or edit callback is required for
local cursor movement. A changed activity value still requires a live
validated Replace action.
