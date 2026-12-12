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
