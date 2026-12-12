# Keyboard and relative pointer on the two adaptive lab boards

Private M6 experiment under [proposal 0045](../proposals/0045-virtual-input.md).
This is a contract for testing the device path. See the
[adaptive evidence](../evidence/adaptive/README.md) for observed outcomes.

## Basis and separation

On 2026-12-12 the independent read-only specification role provided
the public register, event and interaction descriptions before work on
either implementation. The following standards inform that description.

- OASIS Virtual I/O Device (VIRTIO) Version 1.2, initialization, MMIO,
  split virtqueues and Input Device.
- QEMU 7.2 QMP reference, input-send-event, InputEvent, KeyValue,
  QKeyCode, InputButton and InputAxis. QEMU virt and q35 board contracts.
- IBM Personal System/2 Hardware Interface Technical Reference, keyboard
  and auxiliary controller, scan-code sets and pointing-device stream.
- Public input event protocol and code assignments referenced by Virtio.

This work uses observable behavior and numeric interface values only.
No OS or emulator implementation source, platform headers, drivers or
foreign runtime are inputs to RAR. The following seat, delivery, layout,
safety limits and evidence requirements are RAR design choices.

## Authority and reports

In the offline seat profile, only the existing trusted display role
can call operation 18. Both arguments are integers. Use suboperation
1 to initialize the pair once while docked, 2 to poll, 3 to read the
peak number of normalized reports queued at once and 0 to retire. The
second argument must be zero. Initialization and retirement return zero
on success. Poll returns RETRY if no complete report is available.
A denial or device error yields DENIED. Terminal loss, expiration at
3,600 scheduler ticks, 8,192 active operations, a display mode request,
explicit retirement or loss of the shell ends access. The driver retires
both devices together and cannot reconnect until reboot. No address,
interrupt vector or register number crosses this interface.

Use one u64 per report. High and unassigned bits must be zero. Tag 1
in the low byte carries an unshifted US physical key in bits 8–15
and the make bit at 16. Tag 2 carries left button state in bit 8,
a signed 16-bit X difference in bits 16–31 and Y in 32–47. Positive
axes move right and down. Admit -255 through 255 on each axis. Keep
a single pointer, with no acceleration, clipped to the active pixels.

The key byte is a lowercase ASCII letter, digit, space or US punctuation.
Codes 1–4 mean left, right, up and down. Codes 5 and 6 are the independent
Shift keys, 7 and 11 are left and right Control. Use 8 for Backspace,
9 for Tab, 13 for Enter, 27 for Escape and 127 for Delete. Apply the
US shift layer in the workspace. Expose shortcuts as semantic actions.
Ignore duplicate makes and releases with no matching press. Other
modifiers must never leak unrelated text. An unsupported scan sequence
can retire this narrow profile. No raw keys go to applications or logs.

The workspace binds delivery to the exact display, generation and
modalities. Use the [existing action model](adaptive-presentation-v0.md)
for focus traversal, text, selection, cursor, pointer capture, shortcuts,
file operations and dirty regions. Cancel capture on timeout, a keyboard
action that changes its target, display loss or input retirement. Drop
held modifiers and partial gestures before continuing on the touch panel.
Input never selects storage blocks, processes, QMP arguments or grants.

## ARM64 virt-7.2

Inspect the 32 MMIO slots at 0x0a000000 spaced by 0x200. Require
exactly one modern block device and two modern input devices (ID 18).
Read event capability maps via configuration selector 0x11 and event
type as subselector. Check the reported extent before every bit lookup
and require a stable configuration. Identify the keyboard by keys
and the relative mouse by X, Y and BTN_LEFT. Reject ambiguity.

Use MMIO version 2, VIRTIO_F_VERSION_1 only, a 32-entry split queue 0,
one eight-byte writable buffer per descriptor, no output commands, no
interrupt dependence, no indirect descriptors, event index or packed
rings. After confirmed reset, set ACKNOWLEDGE and DRIVER, negotiate and
verify FEATURES_OK, initialize rings before QueueReady and then set
DRIVER_OK. Reserve four aligned supervisor-only RW/NX pages per device
at 0x46018000 and 0x4601c000, after the network reservation. They hold
descriptors, available ring, used ring and buffers respectively. Only
the fixed virtual devices are trusted for coherent identity DMA.

Order all CPU and device ownership transfers. Validate wrapping indices,
count, duplicate completion, ID, exact length and ownership before using a
buffer. Never take an address from a completion. Validate each complete
batch before republishing its descriptors. Fail on configuration changes,
inconsistent device status, unexpected events or framing loss. Stop and
reset on retirement and never reassign the pages, even on reset failure.

Each little-endian event has a u16 type and code and a 32-bit value.
Stage changes through SYN_REPORT (0,0,0). Type 1 carries make, release
or repeat on a key, or button 0x110 on the mouse. Type 2 carries signed
motion with codes 0 and 1 for X and Y. Never expose part of a frame.
Keep finite bounds for pending changes and completed reports.

## x86-64 q35

Use the single virtual i8042 through ports 0x60 and 0x64 only. Bound
each wait, drain and response. Inspect status before reading. Enforce
the auxiliary bit and reject parity or timeout errors. Disable ports
during setup, clear IRQ enable and translation while preserving unrelated
defined configuration and use keyboard scan-code set 2. Disable scanning,
select the set, then enable scanning. Require the mouse to identify as
a three-byte device after defaults and enable stream reporting. Accept
ACK from the requested port only. Retry RESEND a bounded number of times.
No output-port, reset-line or A20 operation.

Interpret F0 as a break prefix and E0 as extended. Consume or reject
unrecognized sequences without exposing fragments as keystrokes. In
each mouse packet require bit 3, accept the left button and reject
overflow. Apply sign extension from the first byte before reversing Y.
Payload bytes have no command-response meaning. Bound the lifetime of
incomplete reports and clear both decoders on retirement.

## Evidence

Submit fixed QMP key, relative and left-button events, in order, to
the only active virtual console. Keep each movement small. Wait for
independent guest processing before the next measured action. A successful
command reply alone proves nothing about delivery. Use mixed case,
fresh digits, a space, editing, keyboard focus and a real control click.
Measure idle, peak reports and service-to-scanout ticks. Cross-check
the visible controls and final text with independent host replay and a
fresh disk reader. Exercise invalid sequences, capture cancellation,
queue pressure, source death, denied calls and expiry separately.
No host UI, external networking, real devices or human input.
