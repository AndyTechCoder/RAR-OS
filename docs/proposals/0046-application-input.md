# Proposed ADR 0046 • Virtual input in a running application

## Context

[The seat study](0045-virtual-input.md) exercised Notes with virtual
devices. [The optional profile](0043-optional-runtime.md) checked
application interaction through a synthetic connector. Verify a real
device path through the same presentation code while preserving the
separation of optional execution and native input ownership.

## Decision

In a new offline lab profile, combine these existing builds. Keep the
same emulated two-device inventory, one-shot seat, trap arguments, private
mappings and worker authority. Only the trusted shell can acquire reports.
It admits one foreground invocation selected on the compact display.
This includes a touch decision on every requested right and on whether
to run the original program. Dock after authorization. The worker
receives only ordinary semantic actions. Retire both devices on loss,
timeout, undock or a change of authority. Return to a fresh presentation
on the compact panel before any further decision.

Reserve the connector for compact touch, display transitions and lab
barriers. Desktop interactions come from the existing virtual keyboard
and relative mouse via bounded, fixed QMP events. Preserve the private
socket, separate pinned containers, output limits and review requirements
of [proposal 0042](0042-adaptive.md). No network, host input, host window,
user data, source checkout, credentials or host directory on a board.

## Alternatives and risks

Reports lack a trusted generation timestamp. A queue drained after a
transition could still contain earlier presses. General access to a
launcher or grant prompt would make Enter or an old mouse-up unsafe.
Keep authority decisions outside this input source. Refuse out-of-scope
reports in the shell even if the launcher sends them. The original
connector path continues to test interactive prompts and lifecycle.

## Validation and replacement

Require identical independent builds and static review before executing
the new profiles. Check operation denials, stale input, held keys, capture
cancellation, draft continuity, original and adapted application behavior,
private storage after reboot and exact scanout on both boards. Keep the
native seat study and the existing optional profiles independent. Omitting
the combined profile removes this path without changing public symbols,
storage, credentials, signed programs or the approval flow.
