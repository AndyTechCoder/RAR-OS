# Two-activity result contract

This private extension to [Universal application formats](universal-formats-v0.md)
is an acceptance target, with independent specification and implementation
roles. On 2026-12-12 the read-only specification role supplied the observable
requirements below. Use public interface knowledge and original signed
test programs only. Keep the existing archive and APK Signature Scheme
v2 requirements and [adaptation rules](adaptation-v0.md).

## Reference behavior

Use the Android Developers public descriptions of the app manifest and
activity element, intents and intent filters, tasks and the back stack,
the activity lifecycle, Activity, Intent and SharedPreferences, and the
DEX 035 format and Dalvik bytecode definitions. Follow the API 28 legacy
startActivityForResult and onActivityResult subset. The deterministic
callback schedule below is local to this two-screen experiment.

## Admission

Allow exactly one exported MAIN/LAUNCHER activity and optionally one
distinct, nonexported activity in the same package with no filters.
Normalize relative names before testing uniqueness. Require concrete
activity classes, public constructors, legal overrides, correct invocation
kinds and superclass calls. Resolve, link and verify the whole package,
including dormant code, before granting a right, beginning a callback or
selecting a route. An unsupported visual transformation in either screen
can select the original route before launch. Malformed code, invalid
identities and denied effects cannot.

Recognize only a verified local component in Intent(Context, Class).
Reject undeclared, implicit, foreign, ambiguous and recursive targets,
alternate tasks, URI grants, unsupported flags and overloads. Permit
one opaque child with standard launch mode and one pending request
with code 0 through 65535. Transfer up to one typed string extra per
direction, with a nonempty key of up to 64 UTF-8 bytes and a value of
up to 384 UTF-8 bytes. Use putExtra and getStringExtra. A missing key
returns null. Copy the values when scheduling a transition. Never pass
a view, object reference, file handle or grant to another activity.
At most one transition may follow an input. It cannot execute before
the initiating callback returns.

## Lifecycle

The launcher creates, starts, resumes and accepts edits. On a forward
request, pause the caller, create, start and resume the child and stop
the caller. Keep its instance and draft without input focus. Require
new input targets even if both screens reuse a control number.

The child can set RESULT_OK (−1) and finish, or cancel with Back.
Cancellation returns RESULT_CANCELED (0) with no data. When returning,
pause the child, restart and start the caller, deliver exactly one result
with the original request code, resume the caller, then stop and destroy
the child. Never publish a late result. Only one screen may receive input.
The trusted Back action dismisses any keyboard before popping a screen.

Pause, resume and display changes preserve the top screen, draft,
arguments and pending request. Owner change, expiry, forced quiescence,
invalid result, exhausted budget or uncertain storage must retire the
whole stack with no retry, route change or delivery. getPreferences
uses an activity-specific namespace within the existing package and
profile. Maintain aggregate ceilings across both screens, including the
suspended roots. These are 16 call frames, 80 live objects, 12 visible
controls, 2,048 planned operations, 32,768 instructions per dispatch,
8,192 events and 2 million instructions per launch. Keep all existing
invocation, mobile service, storage and grant quotas.

## Proof

Install a signed two-class program, edit a fresh challenge, open and
cancel a detail edit, then open it again and return a changed value.
Require an explicit save by the caller and a fresh reopen. Check a
signed variant changing the child callback. Compare lifecycle, request,
result, focus, stale input refusal, grants and durable effects for both
execution paths on both boards and display classes. Include a valid
secondary widget unsupported by the adapter, an invalid secondary class
and a policy refusal. Only the first can trigger the original route.

## Registered application and limits

The lab app is org.example.waypoints with target API 28, minimum 26.
Its distinct Home and Detail classes each own their instance fields,
constructor, view hierarchy, lifecycle, listeners and private preferences.
Only Home can initiate the explicit request. Only the private child can
use the no-argument Intent constructor to return data. Support the
standard child Back implementation and reserve application Back
overrides for the launcher. No class loading, reflection, third activity,
task flags, implicit launch, package resolution service or external
messaging is introduced. A string can be empty. A second distinct key,
a null string or an invalid request aborts the invocation.

The launcher takes the current destination as the draft. Edit stop
passes a copy into Detail. Cancel keeps the draft and restores focus
to Edit stop. A successful reply changes the destination. Save trip
is the only durable action in these registered versions. Release 2
changes the child result key and the parent takes its second reply
branch. Release 3 keeps that behavior and adds a progress indicator
inside Detail, outside the current adaptive widget set. All releases
use a VIEW and optional DOCUMENT ceiling. No delegated grant or mobile
service handle travels in an intent. A separate, unregistered probe
writes the same preference name from each activity to check isolation.

Each instance roots its own activity object, argument, view tree and
reference fields until disposal. Both use one heap, call budget,
preference editor budget and monotonic ID sequence. Only the model
from a completed dispatch is visible. A suspended parent stays rooted
without accepting actions. An event carries the invocation, visible
epoch and current target identifier. A transition is scheduled at a
callback boundary. Never call another activity in the middle of an
application stack frame. A user closing the entire application, an
owner change, a forced shutdown or an exhausted budget discards both
instances without delivering a result.
