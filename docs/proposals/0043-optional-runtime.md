# Proposed ADR 0043 • Optional application runtimes

## Context

The owner wants an independently implemented path for Android and Linux
programs. The operating system, both runtime components and the translating
service must contain zero Android, Linux, ART, AOSP or distribution source
code. RAR-native programs have priority. The owner wants an implementation
able to absorb large design-system changes after the first visual iteration.
[Branch acceptance](../tasks/adaptive-m6-m9.md) calls for observable behavior
on both instruction sets and a real return path when adaptation is unavailable.

## Options considered

An imported userspace, guest OS, proprietary service shim or embedded kernel
violates the source constraint. Directly mapping foreign executables as local
tasks would let a supported CPU call the wrong ABI, increase dependence on
its instruction set and complicate revocation. Wrapping screenshots of
an application in a native window cannot preserve native semantics.

## Decision

Retain a complete native-only build. Add a separately linked, removable
unprivileged RAR service image to the experimental application profile.
Its sole external application peer is a trusted shell. Keep original,
authenticated inputs immutable and use software CPU translation with checked
memory and finite work quotas, including on matching hardware. No executable
output pages, injected native code, host loader or JIT. Direct execution
means interpretation of the original program under the supported contract.
The operating system continues to implement its own traps, permissions,
shapes and lifecycle.

Keep installation, signature and owner policy separate from decoding and
presentation. An installed application's origin, verified publisher,
package identifier and current principal select its records. Enforce
generation floors, allow explicit updates from the same verified publisher
and retire older handles. Only a user-approved subset of the signed request
can be active. In particular, a translated view of a foreign program still
belongs to its original principal. Neither path grants ambient device,
network, document or mobile-service access.

A second-party RAR service may lower a verified program to supported RAR
operations and semantic UI nodes. It has to demonstrate supported behavior
before dispatching a real action. Select the ordinary runtime only for a
specific unsupported adaptation, before invoking the application or exposing
an effect. Preserve the decision for a running session. On malformed input,
unknown authenticity, incompatible signatures, exhaustion, denied access,
revoked rights, failed execution or ambiguous commit, report the problem.
Never reissue a call under a different route. Keep original bytes for
reinstallation and explicit, separately validated reversion. A change of
theme alone cannot alter program behavior or access.

## Consequences and verification

Software translation adds latency. Record costs, instruction limits and
unsupported features per architecture. Compare the same binaries under
both paths, compare semantic results before comparing images, and exercise
fresh processes, revocation, storage loss, malformed input and disposal.
Keep test applications original and reproducible, and distinguish public
format conformance, independent host oracles and execution in a guest.
Record the provenance of every generator and fixture. The provisional
painter is a replaceable component. Preserve native boot, data and
presentation test coverage with the optional worker absent.
