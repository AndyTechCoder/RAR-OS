# RAR OS development branch • M6 through M9

Owner direction, 2026-12-11. Work stays on `codex/rar-os-development`.
Starting point is the M5 merge `2a7dfe122f2537ddb456d7c7c7a905fe1374b301`.
[Native Alpha run 34979342874](https://github.com/AndyTechCoder/RAR-OS/actions/runs/34979342874)
passed on that controller. No v0.5 release tag was visible at kickoff.
Keep all previous profiles, public formats and release assets intact. Branch
acceptance does not publish a release or close the separate consumer roadmap.

## Acceptance journeys

1. **M6 • Adaptive Foundation.** Boot ARM64 and x86-64 on named virtual hardware.
   Run the same application source with private address spaces, enforced
   permissions, timers, preemption, bounded IPC and contained failure. Type
   in Notes on a compact touch display, connect a display and pointer/keyboard,
   continue at desktop width, disconnect and resume. Preserve identity, focus,
   selection, unsaved edits and scroll. Exercise alternate scales, themes,
   accessibility, Unicode text, external display loss and input races. Use
   Files and Terminal on the same documents. Create directories, copy,
   rename, trash and restore files, save multiple notes and verify autosave
   after a fresh boot. Exercise storage faults and lifecycle transitions.
   Measure boot, redraw, input, launch, memory, idle and storage behavior.
2. **M7 • Connected OS.** Add addressing, name resolution, reliable transport
   and authenticated encryption. Use a controlled peer to exercise discovery,
   service identity, connection, data transfer, loss, reordering, cancellation,
   timeouts, tampering and replay. Add local identity and mobile services
   including grants, notifications, location and supported sign-in. Test
   revocation and account switching. Retain offline operation and privacy.
   Record coverage separately for Internet protocols, Wi-Fi and real providers.
3. **M8 • Universal Application Runtime.** Run independent Android packages and
   Linux ELF programs from their original bytes through optional, removable
   RAR implementations. Cover bytecode, native libraries, system calls,
   processes, graphics, lifecycle, input, storage and supported CPU translation.
   Declare architecture, API and application coverage. Test malformed programs,
   exhaustion, crash containment and denied operations. No Linux, Android,
   AOSP or ART implementation code in RAR or its compatibility infrastructure.
   Use public specifications and independently authored test applications.
4. **M9 • Application Adaptation.** Prefer native RAR applications. Translate
   supported foreign UI, navigation, lifecycle, storage, permissions and
   services to RAR semantics. Compare behavior with direct execution. Preserve
   signed input, user state and grants across upgrades. An unsupported
   transformation can use the original runtime. Authentication failure, policy
   denial, malformed input or uncertain side effects can never trigger a more
   permissive retry. Exercise both paths on both CPUs and display classes.
   Publish measured startup, memory and interaction costs alongside coverage.

## Engineering sequence and ownership

One writer maintains this branch. Reuse an independent read-only reviewer for
architecture, correctness, safety and remediation. No merge, publication,
owner-device work, external guest networking or physical testing.
[Proposed ADR 0042](../proposals/0042-adaptive.md) defines the experimental
interfaces and the separately approved cloud lab exception. Follow the
constitution, from-scratch policy, host safety, ADR 0032 and M5 regression
contracts. Keep every acceptance item open until its corresponding proof exists.

- First establish the tool and evidence boundary in `tools/rar-lab/adaptive/`.
- Isolate hardware code in `nucleus/`. Keep shared behavior in `core/`,
  presentation and replaceable workers in `services/`, and native clients
  in `apps/` and `sdk/`. Build and test both ISAs for each integrated change.
- Specify interfaces before implementation in `docs/interfaces/`, publish
  reproducible examples and failure tests in the same branch change. List
  private experiments separately from public interfaces. Do not mount or
  migrate old volumes, reuse a signing secret or silently expand a grant.
- Keep a ledger in `docs/evidence/` with revision, tests, observed behavior,
  remaining work, limits, risks and reviewer findings. Source inspection,
  host testing, simulated guest behavior and physical evidence are distinct.
  No third-party target dependencies or unaudited production crypto claims.
