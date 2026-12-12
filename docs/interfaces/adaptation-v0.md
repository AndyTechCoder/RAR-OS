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
