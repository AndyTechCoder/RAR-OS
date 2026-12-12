# Native client v0

Private M6 extension under [proposed ADR 0044](../proposals/0044-native-clients.md).
The client is a separately linked RAR ELF file inside the reviewed build.
Its code and arithmetic state are never linked into the desktop. The
shell knows the client's event vocabulary, reply schema and presentation.
The existing M5 public demo SDK and earlier adaptive configurations are
unchanged. The first independent client is Calculator.

## Task and channel

A build with rar_pad adds one task after the existing roles. Its slot is 4
in the native-only build or 5 if the compatibility service occupies 4.
Reserve one additional eight MiB physical task arena with the same guarded
stacks and separate page permissions as the [workspace](adaptive-runtime-v0.md).
Validate its ELF image independently and check return addresses against
the executable pages of the correct task. Map no device or user-accessible
shared memory for this slot. No display, input, output, storage, network,
status, mode, idle or exchange access. Only task 0 can exchange words with
the client. Death scrubs both directed queues. No slot reuse in this boot.

One boot probe precedes client requests. The worker verifies denied
operations, observes a hardware preemption and replies to the workspace
challenge with the existing slot-specific transform. It subsequently
parks while idle. In the lab only, a terminal control word outside the
ordinary sequence space ends the test by exercising the client's missing
framebuffer mapping. It must never be reachable from a user action or an
untrusted process. Prove that the workspace continues after the fault.

## Register messages

Use the existing caller-stamped send and receive gates and their four
word FIFOs. Each request is one unsigned 32-bit integer. Bits 31 through
8 contain a sequence starting at 1 and increasing by exactly one, low
eight bits the nonzero action. No wrap, gaps, retransmission, concurrent
requests or out-of-band memory. Each reply has exactly four words.
The high 24 bits of the first must echo the sequence. The remaining
eight bits and three trailing words are typed by the fixed application
schema. Check all fields before publication. Never accept an old reply
under a later action, including after a close or device change.

A sender consumes its sequence before dispatch. A failed send, missing
word, malformed reply, wrong stamp, dead peer, exhausted counter or
absolute deadline ends this client channel for the boot. Use at most
250 monotonic ticks per exchange. Stop presenting stale results on
failure. An arithmetic refusal is ordinary application state and keeps
the client alive. While backgrounded the calculator retains its state
but receives no action. On a user close clear its arithmetic state.
A new foreground instance continues the channel sequence. The client
has no clipboard or persistent storage.

## Calculator

Actions are digits 0 through 9 encoded as 1 through 10, then point,
negate, erase, clear, add, subtract, multiply, divide, equals and percent
as 11 through 20 respectively. Use 21 to read the initial state.
No program supplies coordinates, text, application role or code pointers.
The result type contains these fields.

| Bits | Meaning |
| --- | --- |
| First word 0 through 2 | Pending operation, none or add through divide as 0 through 4 |
| First word 3 through 5 | Normal 0, division by zero 1, range error 2 or input limit 3 |
| First word 6 | The next digit replaces the readout |
| First word 7 | A completed result is present |
| Remaining 96 bits | Readout and left operand, each a 48-bit decimal, least significant word first |
| Decimal 0 through 39 | Unsigned magnitude up to 999999999999 |
| Decimal 40 through 42 | Fractional digits, at most six |
| Decimal 43 | Negative sign |
| Decimal 44 | Decimal point is visible, mandatory if fractional digits are present |
| Decimal 45 through 47 | Zero |

Accept twelve significant input positions at most, including the leading
zero for a fraction. Preserve the point and fractional zeroes during
entry. Use checked decimal arithmetic, round once to six fractional
places with ties to even, strip unnecessary fractional zeroes on
computed results and reject unrepresentable results. Do not silently
evaluate truncated input. A limit warning lets the user backspace or
clear. Division by zero and range errors require a new operand or clear.
Operator keys calculate from left to right. An operator entered before
a right operand replaces the pending operation. Equals with a missing
right operand uses the left operand. Repeated equals reuses the last
operation and right operand. Percent after plus or minus is relative
to the left operand. Otherwise it divides the current value by 100.

Only RAR chooses an application's identity, theme, hit targets, input
routing and focus. Expose equivalent button names and actions through
the semantic tree. Preserve state and the current Notes selection across
display changes. A trusted, explicit Insert in Notes action can insert a
valid displayed result into the native editor as one undoable edit.
The client receives no document name, text, selection or save reply.
Invalid or partial results, read-only and unavailable editors cannot be
inserted. Switching applications must never silently insert a value.

## Verification

Verify arithmetic against an independent exact reference including
rounding, negative values and boundary cases. Exercise malformed replies,
sequence exhaustion, input routing, denied capabilities, preemption,
idle behavior, private memory, termination, application switching and
the retained Notes selection. Check compact touch and docked keyboard
and pointer input on both guest architectures. Confirm insertion, undo,
redo, save and fresh readback, and coexistence with an optional release.
Capture pixels, deployment size and guest timing separately for each
configuration. No physical-device or production performance claim.

## Connector binding

An installed client adds shortcut 35 on the keyboard and a Calculator
launcher with a short Calc tab. At 256 logical pixels with the optional
worker active, Apps holds the fifth client to keep every tab at least
44 pixels wide. The full name remains in the semantic tree. Hardware
digits and decimal points, comma, +, -, *, /, %, = and C or c use exact
ASCII input. Enter evaluates, Backspace erases and Escape returns home.
Validate a complete one to eight byte commitment before forwarding any
key. A stale generation or wrong device dispatches no key. During number
entry repaint only the readout unless focus, a pointer, navigation or an
error requires greater coverage. The reference compares retained pixels
with complete renders across all three scales and themes.

In the lab, use one absolute deadline from the first queue check through
the last read and reject a nonempty queue before or after the exchange.
The terminal probe is enabled by a separate tester acknowledgement after
the event loop. The workspace drops the cached view and retires the
channel before showing the document again. A native application may
rely on its caller-stamped slot number only within one boot.

## Abandoning a channel

In the two native-client configurations only, private trap 17 with the
Calculator slot and zero closes the calling workspace's own connection.
Only the workspace can invoke it. No arbitrary task control, slot reuse,
process termination or memory access. Clear both four-word queues exactly
once, wake the client and make all later sends and receives on this pair
report a closed peer. This also handles a late response after timeout.
The fixed client exits when its only peer closes. The scheduler can park
the workspace normally while the client is still live. Ordinary closure
of a calculator window sends Clear and retains the boot channel.

Check both the arrival and the return time of a terminal acknowledgement.
An absent client, interrupted exchange or incomplete retirement invalidates
the lab evidence. Native storage, other channels and the workspace remain
available. The monitor represents a retired client with an impossible
request count. It never interprets a prior readout as a current result.
