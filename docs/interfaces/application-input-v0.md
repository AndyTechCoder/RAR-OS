# Keyboard and mouse inside optional applications

Private M6, M8 and M9 study under [proposal 0046](../proposals/0046-application-input.md).
The independent reviewer supplied interaction and failure requirements on
2026-12-12 before the combined implementation. Reuse the
[existing virtual input ABI](virtual-input-v0.md), [application boundary](runtime-isolation-v0.md)
and [semantic controller](adaptation-v0.md).

## One session

1. In touch mode choose a signed application, the execution path and
   explicit grants. The trusted shell receives a checked foreground
   picture. Device input must be unavailable on a principal change,
   review, approval, system message or unpainted presentation.
2. Dock once. Require exactly keyboard and pointer, a non-panel display
   and a new generation. Bind the account, application invocation,
   selected release, grant set, initial session, display and generation.
   Only task 0 may acquire, poll, read counters or retire the seat.
   Check all four denials from the optional worker during operation.
3. Poll while parked between reports. Check expiry, liveness, pending
   autosave and capture deadlines. The device grant lasts at most
   3,600 ticks and 8,192 operations with a 32-report queue.
4. On normal undock cancel before touch input. The authorized draft,
   caret, selection and bounded scroll survive the return to the panel.
   On loss invalidate delivery first, hide private content when authority
   ends and report failure without retrying an uncertain action. No
   reconnection or new authority until a new boot.

## Delivery

Apply the same unshifted US positions, Shift layer, modifiers, duplicate
make suppression, orphan break suppression and relative pointer clipping
as the native seat. A report can generate at most one ordinary event
against the current painted sequence. Pointer press does not activate a
target. Movement away cancels the target permanently. Require release on
the same rendered control within 200 ticks of the original press. A key
during a press cancels it. Motion cannot extend its lifetime.

Use Tab and Shift-Tab for traversal, Enter for the focused action, printable
characters for text, Backspace and Delete for editing, arrows for navigation
and Shift with a horizontal arrow for selection. Control with A, C, X or
V operates on the invocation-local field and private clipboard. Vertical
arrows in the original console scroll the current response. Delete in an
empty terminal must not submit end of file. Map physical terminal Delete
to the shell's local forward-delete action. Keep serial code 18 reserved
for terminal EOF with an empty draft. The internal key cannot arrive from
the serial parser. On the authenticated v1 Pocket Card saved preview
alone, Escape returns to editing through the application's Back callback.
No other keyboard action is available there.

A focus change blocks held keys until genuine break, including both Shift
and Control pairs. Suppress chords while a modifier is blocked. Pointer
release during cancellation has no effect. Refuse launcher controls,
trusted navigation, permissions, installation, updates, account changes,
discard and sharing. Restrict input to the admitted application body.
Neither a delayed report nor a packet burst can acquire another binding.
Never forward a raw key, modifier, relative report or host clipboard.

## Evidence

Exercise input on the adapted and direct paths, a new disk reader, app
storage, stale and overlapping actions, pointer cancellation and a
held key or button at undock. Check physical scanout against host
composition, including the touch view after return. Check expected
application transitions independently of the guest. Report raw and
ignored reports, semantic events, cancellations, writes, idle, queue peak
and timing. Retain the earlier virtual Notes and connector exercises.
