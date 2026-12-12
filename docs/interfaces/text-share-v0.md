
# Plain text from an application to RAR Notes

Private M8 and M9 profile extending the [application contract](universal-formats-v0.md),
[Activity behavior](activity-result-v0.md) and [presentation policy](adaptation-v0.md).
A user can send a short text from an authenticated Android application
to an independent new note. The same release can use the automatic
translation or the original execution route. Neither execution route
receives a capability to read or edit native workspace documents.

## Specification provenance

On 2026-12-12 the independent read-only specification role described
the observable API and lifecycle before the writer began implementation.
The basis is public API knowledge and these Android Developers references.

- [Intent](https://developer.android.com/reference/android/content/Intent)
- [Activity](https://developer.android.com/reference/android/app/Activity)
- [Sharing simple data](https://developer.android.com/training/sharing/send)
- [Receiving simple data](https://developer.android.com/training/sharing/receive)
- [Intent filters](https://developer.android.com/guide/components/intents-filters)
- [Activity lifecycle](https://developer.android.com/guide/components/activities/activity-lifecycle)

No Android, Linux, AOSP, framework, library or SDK implementation code is
used to define or implement this behavior. All application sources and
test data are original. The permission rule, byte cap, single pending
request, mandatory chooser, Notes draft and recovery behavior below are
specific to RAR. This document describes a target for tests. Check the
[branch evidence](../evidence/adaptive/applications.md) for observed support.

## Outgoing interface

Use the following declarations with an independently verified invocation
kind, exact receiver, argument and result types. Constructors are direct.
The factory is static. Support ordinary Activity calls where a valid
symbolic owner names the concrete verified subclass.

| Owner | Method | Descriptor |
| --- | --- | --- |
| android.content.Intent | `<init>` | `()V` |
| android.content.Intent | `<init>` | `(Ljava/lang/String;)V` |
| android.content.Intent | setAction | `(Ljava/lang/String;)Landroid/content/Intent;` |
| android.content.Intent | setType | `(Ljava/lang/String;)Landroid/content/Intent;` |
| android.content.Intent | putExtra | `(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;` |
| android.content.Intent | putExtra | `(Ljava/lang/String;Ljava/lang/CharSequence;)Landroid/content/Intent;` |
| android.content.Intent | createChooser | `(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;` |
| android.app.Activity or android.content.Context | startActivity | `(Landroid/content/Intent;)V` |

Use an implicit target with action `android.intent.action.SEND`, type
`text/plain` and exactly one key `android.intent.extra.TEXT`. Admit literal
inlined constants and immutable strings. An empty intent has no action,
type or extra. Setter calls update their own field and return the receiver.
Writing the same key replaces the old value. Do not combine external
attributes with an explicit local component or confuse these objects
with an Activity result.

A factory chooser is a distinct outer object with the supplied inner
intent. The optional chooser title has no presentation authority.
Reject nested choosers, missing targets, chooser callbacks, null or
unrecognized fields, unsupported payload types and unrelated extras.
Direct and wrapped sends both require the RAR picker. Android may let a
direct intent resolve to a default. RAR always requires a new decision.

Only accept 1 through 256 UTF-8 bytes. Preserve the original Unicode scalar
sequence, punctuation, spaces, combining marks, supplementary characters
and LF line breaks. Reject CR including CRLF, NUL, malformed encoding,
unpaired surrogates, bidi overrides and disallowed controls. Do not
truncate, normalize, follow links, execute markup, read files or initiate
network requests. No URI, stream, attachment, HTML, multi-send, recipient
list, arbitrary target package, permission flag, selector or clipboard.
A valid unimplemented construct, malformed object or refused capability
cannot choose a more permissive runtime. This subset has no catchable
ActivityNotFoundException or SecurityException. A failed link or an
unsupported request has an explicit local refusal path.

## Handoff and return

Require a user-initiated foreground action. Allow one pending send.
Snapshot the complete validated payload when startActivity runs. It
returns void. Code following the call in the same callback still runs.
A later object mutation cannot change the snapshot. Do not publish a
request from an incomplete or faulted callback or let a second launch
replace it. There is no synchronous result, success callback, or
onActivityResult. Keep local Activity results independent.

Use trusted shell chrome and the verified sender identity. Present a
meaningful preview with a clear boundary between application text and
system controls. Bind the request to account, immutable source release,
invocation, current presentation, text and the native destination. A
pending decision must pause the sender after the initiating callback.
If the sender is hidden, stop it. Re-entry after Stop uses Restart,
Start and Resume. Do not replay the initiating click. Retain the
original application state, including unsaved source edits.

The only destination in this profile is the RAR Notes service. It has
no Android manifest or package. A user selects Notes and then explicitly
chooses whether to save the separate draft. Never replace an existing
document or insert at its current selection. Preserve the editor and
its undo history. If the editor cannot safely accept a new draft, refuse
the transfer locally. A draft without approval is transient. Back or
Cancel must not change the native tree. After saving, normal document
operations apply. Never expose the workspace's names, contents, storage
addresses or selected text to the sender.

Recheck the lease, identity, available space and write policy at the
decision. Invalidate pending work on revocation, death, profile change,
upgrade, loss of authority or expiry. Reflow can retain a live decision
but invalidates the previous input generation. Replayed confirmations
cannot deliver again. Never retry on a failed or ambiguous commit.
Preserve a failed approved draft in memory with an explicit local error.
Diagnostic records contain synthetic digests and counters only.

## Acceptance

- Compare unwrapped and wrapped sends, both constructors, both extra
  overloads, repeated setters, text after mutation and callback failures.
- Exercise each execution route and both guest boards. Check native
  touch, docked pointer and keyboard, scale changes and stale input.
- Cover malformed or empty text, unsupported types and wrong owners.
  Confirm drafts cannot be issued without a current foreground action.
- Check refusal with a dirty editor, revocation at confirmation,
  cancellation, repeated approval, storage failure and fresh readback.
  Bind the delivered text, source, selected route and resulting native
  document to their expected identities.
- An Android receiving Activity, manifest filter resolver, third-party
  service chooser and automatic preference for a default handler each
  require separate tests before claiming support.

## Profile and storage rules

In this version only the signed single-activity Pocket card update can
offer text to Notes. Admission rejects a multi-activity program that can
call this outgoing interface, before creating a lease. This preserves the
separate result protocol. The shipped card uses a single-line field.
Line breaks are exercised in the program, codec and document tests.

The trusted shell explains that people using either local profile can
read the copy in the shared native workspace. No application receives a
document grant to that workspace. Select Notes on a separate row from Save. Cancel never
creates a copy. Clear keyboard selection when a decision changes, and
require a new frame after any scale or screen transition. A second tap
at the old Notes position cannot save even with a fresh generation.

On approval create one root file named Shared card. When that name is
in use, try Shared card 2 and the next free integer suffix up to the
workspace limit. A busy, full or read-only tree refuses before any write.
If the document was added and durable storage reports an error, quarantine
subsequent writes to that workspace. Keep the approved copy in memory and
display a native storage error. Neither Save nor Finish can resubmit it.
Check the file identifier, parent, version, name and contents from the
readback. Only the native shell can inspect the resulting record.
