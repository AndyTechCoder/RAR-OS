# A location request from a running application

Private extension to [Android application behavior](universal-formats-v0.md),
[adaptation](adaptation-v0.md), [trusted presentation](runtime-isolation-v0.md)
and [RAR Mobile Services](mobile-v0.md). A signed application can ask the
person using it for a foreground location fix. The application starts
without access. Both interpreters use the same trusted RAR decision and
provider. The installation receipt stores no answer or location.

## Observable specification and provenance

On 2026-12-12 the independent read-only specification role supplied the
public behavior, bytecode formats and acceptance cases before the writer
implemented this feature. Reference identifiers from public API knowledge
include Android Developers [Activity](https://developer.android.com/reference/android/app/Activity),
[Context](https://developer.android.com/reference/android/content/Context),
[PackageManager](https://developer.android.com/reference/android/content/pm/PackageManager),
[manifest declarations](https://developer.android.com/guide/topics/manifest/uses-permission-element),
[runtime permissions](https://developer.android.com/training/permissions/requesting),
[foreground location](https://developer.android.com/develop/sensors-and-location/location/permissions/runtime)
and [approximate location in Android 12](https://developer.android.com/about/versions/12/behavior-changes-12#approximate-location).
The [DEX format](https://source.android.com/docs/core/runtime/dex-format),
[bytecode](https://source.android.com/docs/core/runtime/dalvik-bytecode)
and [instruction formats](https://source.android.com/docs/core/runtime/instruction-formats)
define the encodings. No platform implementation, app library, vendor SDK
or third-party application code was used. The small limits, interaction
policy and IPC below are RAR decisions. They do not claim equivalence to
any complete platform or a particular vendor's permission dialog.

## Application calls

| Public method | DEX descriptor | Contract |
| --- | --- | --- |
| Context.checkSelfPermission | `(Ljava/lang/String;)I` | Current status, no UI, no grant use. Activity receivers inherit this method. |
| Activity.requestPermissions | `([Ljava/lang/String;I)V` | Copy the names and code during the call. Return to the caller. |
| Activity.onRequestPermissionsResult | `(I[Ljava/lang/String;[I)V` | Public instance callback with the same code, ordered names and results. Calling the matching base method is optional. |
| String.equals | `(Ljava/lang/Object;)Z` | Compare the text of strings, false for null or other types. |

Support the exact manifest names `android.permission.ACCESS_COARSE_LOCATION`
and `android.permission.ACCESS_FINE_LOCATION`. Accept a coarse-only list
or both once each in either order, and codes 0 through 65535. An ordinary
grant is 0 and a denial is signed −1. Accept requests only from a verified
single-activity program declaring the requested rights. Require the
matching public callback. A click in the current foreground instance may
submit one request. A pending request cannot be replaced. No requests
from lifecycle callbacks, a worker thread or a second activity. No mixed
share, external activity, background permission, rationale or settings API.

The successful click returns before the framework pauses the activity.
Suspend input, delivery of mobile services and drawing by the app while a
trusted decision is pending. A successful return to the same live instance
restores service visibility, invokes its permission callback and then
resumes it before publishing its next view. A denial is a normal result.
Back or an interrupted prompt for a still-valid caller returns the same
code and **two empty, non-null arrays**. Already approved access can only
be reported if still valid. No automatic renewal or new use allowance.
A lost caller, switch of profile, revoke, lock, update, stale command,
failed callback or uncertain delivery cannot transfer access, retry an
operation or cause a route change. Callback arguments are ordinary app
data. Modifying a result array cannot modify a grant.

## Arrays in DEX 035

Support one-dimensional `[Ljava/lang/String;` and `[I` arrays of zero,
one or two elements. Both use a single reference register and L in the
short form of a prototype. The request and callback use VLI and VILL.
Initialize elements to null and 0 respectively. Preserve aliasing and
retain strings reachable from live arrays when reclaiming heap objects.

| Instructions | Formats | Checks |
| --- | --- | --- |
| array-length (21), new-array (23) | 12x, 22c | Reference array operand or integer length and exact type constant |
| filled-new-array (24, 25) | 35c, 3rc | Check each explicit or consecutive register and immediate object result |
| aget, aget-object (44, 46) | 23x | Exact array component, signed index, typed destination |
| aput, aput-object (4b, 4d) | 23x | Compatible value, exact array component and signed index |

Numbers above are hexadecimal. Check type flow and all register and
instruction boundaries before activation. The direct and lowered engines
share these checks. A null receiver, invalid store, incompatible component,
negative length, out-of-bounds access or budget violation fails closed.
There are no general Java exceptions, reflection, multidimensional arrays,
variable external allocations or array-data payloads in this profile.

## Trusted request and answer

The original Lookout demo starts with presentation only, even though its
signed declaration includes both location scopes. A prompt is available
only after a trusted action on its verified location button. Associate it
with the signed release, route, account session, active incarnation,
activity, request code, order, view epoch and exclusive deadline. Use a
dedicated paused response in the private protocol. Only an answer for
that request or termination may leave the pending state. No worker string
or control supplies the prompt labels, button geometry or default choice.

Identify the verified app and profile. Explain the purpose, scope and
lifetime. Keep the first selection separate from confirmation. A fresh
choice can approve approximate location alone or explicitly both
approximate and precise when requested. Neither selecting an accuracy nor
changing the display grants anything. The trusted broker checks scope and
issues separate bounded foreground tickets only on confirmation. Recheck
at service access. Round approximate replies per the M7 rule. Represent a
stale or absent fix as unavailable. Access expires no later than the active
session. Closing, switching or withdrawing access retires tickets. A
live decision cannot survive a restart. Synthetic positions only.

## Acceptance cases

Compare the same signed bytes through direct and adapted execution.
Demand a visible result derived by the program from its actual arrays.

| Request or event | Observable result |
| --- | --- |
| Coarse, code 0, approve approximate | Code 0, coarse name and [0] |
| Coarse then fine, approve approximate | [0, −1] |
| Fine then coarse, approve approximate | [−1, 0] |
| Both with explicit approval, code 65535 | Code 65535 and [0, 0] |
| Refuse both | Both names and [−1, −1] |
| Cancel a live request | Original code with zero names and zero results |
| Mutate names after requesting or results after callback | Frozen order and unchanged trusted authority |
| Lost caller, replay, expiry or stale approval | No new consent or sample |
| Invalid DEX, undeclared, duplicate, null, overlong or fine-only names | Admission failure or contained error before prompting |

Test service checks separately from actual location use. Include offline
and exhausted providers, resize, keyboard traversal, fresh and stale touch,
account changes, budget failures and process loss. Compare guest evidence
with host replay on both architectures. Record measured limits and any
profile exceptions in the [application ledger](../evidence/adaptive/applications.md).

## Rendering the accuracy of a fix

The independent specification role also provided a 2026-12-12 addendum
based on [Location](https://developer.android.com/reference/android/location/Location),
[Java String](https://docs.oracle.com/en/java/javase/17/docs/api/java.base/java/lang/String.html),
[JLS 5.1.3](https://docs.oracle.com/javase/specs/jls/se17/html/jls-5.html#jls-5.1.3)
and the same DEX 035 instruction references. Lookout can show the granted
scope beside the horizontal uncertainty of a synthetic fix in meters.
Accuracy is an estimated radius at 68% confidence. A larger value
indicates greater uncertainty. Permission alone implies no measurement.

After a successful provider call, `hasAccuracy()Z` checks availability
and `getAccuracy()F` returns one binary32 word. The M7 provider admits
integer meters from 1 through 1,000,000. All are exactly representable.
`float-to-int` (87 hex, format 12x) converts toward zero, clamping to
signed 32-bit endpoints on overflow or infinity. NaN becomes zero.
Test fractional values of both signs, subnormals, infinities, both zeros,
2,147,483,520 and the range boundaries independently of provider checks.
`String.valueOf(I)Ljava/lang/String;` formats signed decimal text.
`String.concat(Ljava/lang/String;)Ljava/lang/String;` appends the
characters, returning the receiver for an empty suffix. A null reference
fails. Retain the existing text, object and instruction limits. The
application itself formats the figure and handles missing accuracy.

## Private lab transport for Lookout

Append Lookout as item 21. Its pinned release accepts only presentation
at launch. An independent shell check restricts a request to activation
of the measured application's visible, enabled button 4. The request
code is 49 and the list order is coarse then fine in this release. A
different verified program requires its own authority review. All variants
of other request shapes stay inside the host conformance suite.

- Worker response 25 carries positive invocation and next epoch (u64),
  code (u16), and list order (byte 0 coarse, 1 coarse then fine, 2 fine
  then coarse). The paused activity supplies no prompt text or pixels.
- Command action 17 carries the same code and order, answer (byte
  0 cancel, 1 deny, 2 approximate, 3 precise) and orientation (byte
  0 portrait, 1 landscape). The existing invocation and epoch fields
  must match the currently paused caller. Multibyte integers use
  little endian. Reject extra bytes, invalid tags, unmatched responses,
  unrequested accuracy and commands for another activity. Reporting
  pre-existing access is a host test capability with no wire encoding.
- The decision expires after 3,000 ticks or on loss of the presentation
  lease, whichever comes first. A live timeout cancels the request.
  Reaching the exclusive deadline cannot grant a ticket. A process death,
  session change, withdrawal or unexpected reply retires the decision.
- This profile authorizes one foreground reading per confirmation.
  Precise grants both scopes, subject to a shared limit of one sample.
  Restrict the ticket lifetime to the answer turn. Retire both scopes
  when the provider is used or before publishing the returned view,
  including on failure. A later check needs new user input and consent.
  A request never grants storage, notification, background, network
  or identity access.
