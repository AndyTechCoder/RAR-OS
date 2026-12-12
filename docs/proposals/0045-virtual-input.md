# Proposed ADR 0045 • A keyboard and mouse in the adaptive lab

## Context

M6 already checks connector and gesture frames on ARM64 and x86-64. Those
frames bypass the keyboard and pointer transports. The developer also needs
to see whether device reports select the intended controls and preserve
a draft as the user moves between a small panel and a desktop.

## Decision

Use a dedicated offline test profile with one keyboard and one relative
mouse per board. Use the existing q35 emulated controller on x86. Bind two
modern Virtio input devices over MMIO on the ARM virt board. The kernel
validates and normalizes bounded reports. A one-use trap delivers them only
to the existing trusted presentation role during its docked session. The
workspace owns text, focus, cursor and gesture policy. No changes to
application privileges, existing profiles, boot archives or disk formats.

Use only reviewed, fixed synthetic QMP commands through the emulator's
private socket. The challenge comes from the trusted lab. The serial
channel remains available for panel touch, display transitions, evidence
barriers and diagnostics. Never send desktop text, coordinates or key
codes to the guest over it. Do not attach a host input device, a host
window, a host clipboard, a shared directory, a passthrough resource or
a network. Apply the [branch controller rules](0042-adaptive.md) to both
the new device inventory and the experiment. Require an independent
review of the precise source and launcher before a first guest test.

## Alternatives

Keeping the connector alone leaves transport and report parsing untested.
A PCI Virtio path for both boards would bring bus mastering, capability
walking and DMA into the x86 trust boundary. A USB controller would add
a transfer scheduler and device model beyond the scope of this check.
The split transport keeps each authority narrow. Both use the same
[normalized reports and user interface](../interfaces/virtual-input-v0.md).

## Security and consequences

The polled adapters use a small fixed resource budget on one virtual CPU.
Input loss must cancel outstanding presses. Retire on protocol failure,
timeout, undock or workspace death. Keep driver pages supervisor-only
and permanently reserved. Only the emulated ARM devices have DMA. A
physical deployment would need its own isolation review and performance
measurements. The user cannot use these devices to unlock a principal,
grant authority or request a host operation.

## Validation and replacement

Verify malformed reports, bounded queues, held modifiers, focus changes,
display loss, exact document readback after reboot and actual guest display
output on both boards. Keep the earlier connector-only suite. A future
transport may implement the same normalized reports after its own review.
Omitting this profile removes the trap, the extra mapped pages and the
driver code together.
