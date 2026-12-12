# RAR OS

RAR OS is a from-scratch, privacy-first, adaptable operating system intended to scale from tiny ecosystem devices to personal computers, robots, vehicles, servers, and future hardware categories.

## Development branch

The [M6–M9 work](docs/tasks/adaptive-m6-m9.md) on
`codex/rar-os-development` runs on two virtual machines, ARM64 virt-7.2
and x86-64 q35. These are experimental profiles with disposable data.
Published releases and their recovery paths are separate.

[![RAR Notes with a keyboard selection on a docked ARM64 desktop](docs/evidence/adaptive/screens/docked.png)](docs/evidence/adaptive/screens/README.md)

[See the original guest displays](docs/evidence/adaptive/screens/README.md)
for touch, desktop, permissions, native apps and compatibility.

| Milestone | What the lab exercises | Results |
| --- | --- | --- |
| M6 · Adaptive Foundation | Keep a Notes draft and selection when switching between touch and desktop input. Manage the same files through Files and Terminal. Run Calculator as a separate native program. | [Boot, input, storage and performance](docs/evidence/adaptive/README.md) |
| M7 · Connected OS | Pair isolated RAR devices, authenticate a transfer, approve it on both screens and verify the document after reboot. Exercise expiry, cancellation, loss and revoked service grants. | [Protocols and mobile services](docs/evidence/adaptive/connected.md) |
| M8 · Universal Application Runtime | Run independent signed APK and Linux ABI ELF examples for either application CPU on either board. Remove the optional runtime and keep using native apps. | [Program coverage and limits](docs/evidence/adaptive/applications.md) |
| M9 · Application Adaptation | Translate supported application operations into RAR controls and services. Compare the same signed inputs with direct interpretation, including upgrades, private state and permission prompts. | [Application evidence](docs/evidence/adaptive/applications.md) |

Native applications come first. The optional engines implement a documented
subset of public formats and behavior from scratch. They include no Linux,
Android, AOSP or ART implementation code. An unsupported transformation can
use the original program inside the same RAR restrictions. A failed signature
or a refusal ends the request. See [application selection](docs/interfaces/adaptation-v0.md)
and the [implementation and interface index](docs/README.md#development-branch).

The project uses an [independently reviewed cloud lab](tools/rar-lab/adaptive/README.md).
Its synthetic devices, controlled peers and test identities limit what these
results establish. Physical hardware, public network services and general
application compatibility still need their own evidence. Never build or
execute RAR OS on the owner's Mac or SSD.

## Earlier milestones

Gate 0 was approved on 2026-07-16. [ADR 0032](docs/adr/0032-fast-track-alpha.md)
governs the Fast-Track Alpha milestones.

- [M5 Expansion progress and evidence](docs/evidence/m5-progress.md)
- [M4 Modern runtime](docs/evidence/m4-runtime-progress.md) · [v0.4.0-modern-alpha](https://github.com/AndyTechCoder/RAR-OS/releases/tag/v0.4.0-modern-alpha)
- [M3 Desktop guide](docs/desktop-implementation.md) · [v0.3.0-usable-alpha](https://github.com/AndyTechCoder/RAR-OS/releases/tag/v0.3.0-usable-alpha)
- [M2 Platform](docs/evidence/platform-milestone-2.md) · [v0.2.0-platform-alpha](https://github.com/AndyTechCoder/RAR-OS/releases/tag/v0.2.0-platform-alpha)

## Platform and Foundation references

- [Platform evidence](docs/evidence/platform-milestone-2.md)
- [Platform implementation](nucleus/platform/README.md)
- [Platform private fixture contract](docs/interfaces/platform-runtime-v0.md)
- [Platform milestone](docs/tasks/fast-track-alpha-milestone-2.md)
- [Platform cloud lab](tools/rar-lab/platform/README.md)

- [Foundation evidence](docs/evidence/foundation-milestone-1.md)
- [Foundation implementation](nucleus/foundation/README.md)
- [Foundation milestone](docs/tasks/fast-track-alpha-milestone-1.md)
- [Foundation cloud lab](tools/rar-lab/foundation/README.md)

## Project documents

- [Specification index](docs/README.md)
- [Backlog](BACKLOG.md)
- [Constitution](docs/constitution.md)
- [Release roadmap](docs/release-roadmap.md)
- [Release 0 implementation tasks](docs/tasks/release-0.md)
- [Owner approval record](docs/approval-record.md)
- [Initial publication record](docs/publication-record.md)
- [Host Mac safety policy](docs/host-safety.md)
- [V1 alpha execution runbook](docs/v1-alpha-execution.md)

The canonical public repository is `AndyTechCoder/RAR-OS`.
