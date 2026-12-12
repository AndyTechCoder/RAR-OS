# RAR OS Specifications

Status: Gate 0 approved on 2026-07-16

## Development branch

- [M6–M9 acceptance journeys](tasks/adaptive-m6-m9.md)
- [Proposed ADR 0042 • Portable services and compatibility](proposals/0042-adaptive.md)

- [Adaptive evidence](evidence/adaptive/README.md), [connected devices](evidence/adaptive/connected.md), [application comparisons](evidence/adaptive/applications.md)
- [Cloud lab procedure](../tools/rar-lab/adaptive/README.md)

### Native applications and devices

- [Runtime and boot contract](interfaces/adaptive-runtime-v0.md)
- [Documents, settings and recovery](interfaces/adaptive-documents-v0.md)
- [Presentation, displays and input](interfaces/adaptive-presentation-v0.md)
- [Virtual keyboards and pointers](interfaces/virtual-input-v0.md) · [proposal 0045](proposals/0045-virtual-input.md)
- [Input inside a running app](interfaces/application-input-v0.md) · [proposal 0046](proposals/0046-application-input.md)
- [Independent native clients](interfaces/native-client-v0.md) · [proposal 0044](proposals/0044-native-clients.md)

### Connections and mobile services

- [Local profiles and grants](interfaces/mobile-v0.md)
- [Transport, authentication and encryption](interfaces/connected-v0.md)
- [Approval on both devices](interfaces/paired-review-v0.md)
- [Send a saved copy from Notes](interfaces/notes-nearby-v0.md)

### Optional application engines

- [Isolation and service calls](interfaces/runtime-isolation-v0.md) · [proposal 0043](proposals/0043-optional-runtime.md)
- [APK, DEX, ELF and instruction coverage](interfaces/universal-formats-v0.md)
- [Freestanding compiler and console ABI](interfaces/compiler-abi-v0.md)
- [Packing List commands and native controls](interfaces/packing-list-v0.md)
- [Route selection, updates and UI](interfaces/adaptation-v0.md)
- [Activity navigation and results](interfaces/activity-result-v0.md)
- [Compiled resources and orientation](interfaces/compiled-resources-v0.md)
- [Text sharing](interfaces/text-share-v0.md)
- [Location prompts and callbacks](interfaces/permission-result-v0.md)
- [Independent application fixtures](../tests/compat/README.md)

## Foundation

- [Constitution](constitution.md)
- [Glossary](glossary.md)
- [From-Scratch and Dependency Policy](from-scratch-policy.md)
- [Replaceability](replaceability.md)
- [Simplicity Principles](simplicity-principles.md)

## Product and architecture

- [Release Roadmap](release-roadmap.md)
- [Tiers and Profiles](tiers-and-profiles.md)
- [System Architecture](architecture.md)
- [Security and Recovery](security-and-recovery.md)
- [Interfaces and Formats](interfaces-and-formats.md)
- [RAR Lab](rar-lab.md)
- [Host Mac Safety Policy](host-safety.md)

## Process

- [Documentation Policy](documentation-policy.md)
- [Implementation Handoff](handoff.md)
- [Gate 0 Approval Record](approval-record.md)
- [Initial Publication Record](publication-record.md)
- [Fast-Track Alpha Milestone 1](tasks/fast-track-alpha-milestone-1.md)
- [Fast-Track Alpha Milestone 2](tasks/fast-track-alpha-milestone-2.md)
- [Fast-Track Alpha Milestone 3](tasks/fast-track-alpha-milestone-3.md)
- [Fast-Track Alpha Milestone 4](tasks/fast-track-alpha-milestone-4.md)
- [Desktop-v0 private runtime contract](interfaces/desktop-runtime-v0.md)
- [Release 0 Task Packets](tasks/release-0.md)
- [Sprint Alpha Vertical Implementation Packet](tasks/sprint-alpha-vertical.md)
- [Sprint Alpha Milestone A execution map](tasks/sprint-alpha-milestone-a-execution-map.md)
- [Sprint Alpha Milestones B–G execution and evidence map](tasks/sprint-alpha-milestones-b-g-execution-map.md)
- [Sprint Alpha accepted-evidence publication/recovery task packet](tasks/sprint-alpha-accepted-evidence-publication.md)
- [Sprint Alpha boot/platform contract integration task packet](tasks/sprint-alpha-boot-platform-contract-integration.md)
- [Sprint Alpha compact PCI BDF integration task packet](tasks/sprint-alpha-compact-bdf-integration.md)
- [Sprint Alpha ADR 0024 controller/helper integration packet](tasks/sprint-alpha-controller-helper-integration.md)
- [Sprint Alpha ADR 0024 C1 contract-closure packet](tasks/sprint-alpha-controller-helper-c1-contracts.md)
- [Sprint Alpha ADR 0024 C2 observer-discovery packet](tasks/sprint-alpha-controller-helper-c2-observer.md)
- [Sprint Alpha ADR 0024 C3V exact-set verification packet](tasks/sprint-alpha-controller-helper-c3v-verifier.md)
- [Initial Codex Handoff Prompt](handoff-prompt.md)
- [V1 Alpha Codex Execution Runbook](v1-alpha-execution.md)
- [GitHub Actions account-unblock runbook](runbooks/github-actions-account-unblock.md)
- [Sprint Alpha 0.1](sprint-alpha.md)
- [Sprint Alpha Dashboard](sprint-alpha-dashboard.md)
- [Security Remediation Status](security-remediation-status.md)
- [Durable Sprint Status](../SPRINT_STATUS.md)
- [Project Backlog](../BACKLOG.md)

## Architecture decisions

- [ADR 0001: Staged Releases](adr/0001-staged-releases.md)
- [ADR 0002: Hybrid Microkernel](adr/0002-capability-kernel.md)
- [ADR 0003: Rust, Assembly, and ABI](adr/0003-rust-assembly-abi.md)
- [ADR 0004: Components, Capabilities, and RID](adr/0004-components-capabilities-rid.md)
- [ADR 0005: RAR Formats](adr/0005-rar-formats.md)
- [ADR 0006: Storage and Recovery](adr/0006-storage-recovery.md)
- [ADR 0007: Cryptography](adr/0007-cryptography.md)
- [ADR 0008: RAR Lab and Hardware](adr/0008-rar-lab-hardware.md)
- [ADR 0009: Cumulative Tiers and Profiles](adr/0009-cumulative-tiers-and-profiles.md)
- [ADR 0010: Staged Self-Hosting Toolchain](adr/0010-staged-self-hosting-toolchain.md)
- [ADR 0011: Release 0 Reproducibility Gate Phasing](adr/0011-release-0-reproducibility-gate-phasing.md)
- [ADR 0012: Release 0 Host Bootstrap Trust and Snapshot](adr/0012-release-0-host-bootstrap-trust-and-snapshot.md)
- [ADR 0013: Pre-Copy Trust Boundary and MMIO Authority](adr/0013-pre-copy-trust-and-mmio-authority.md)
- [ADR 0014: Hardware Binding and Record Identity](adr/0014-hardware-binding-and-record-identity.md)
- [ADR 0015: Deterministic Validation Precedence](adr/0015-deterministic-validation-precedence.md)
- [ADR 0016: Release 0 Entry Validation and Authority Closure](adr/0016-release-0-entry-validation-and-authority-closure.md)
- [ADR 0017: Sprint Alpha 0.1 and Cloud Development Lab](adr/0017-sprint-alpha-development-lab.md)
- [ADR 0018: End-of-Week Alpha Demonstrator](adr/0018-end-of-week-demonstrator.md)
- [ADR 0019: Alpha Layer Signing Profile](adr/0019-alpha-layer-signing.md)
- [ADR 0020: Alpha Reference-Oracle Isolation](adr/0020-alpha-reference-oracle-isolation.md)
- [ADR 0021: Alpha Boot Payload and Handoff Boundary](adr/0021-alpha-boot-payload-boundary.md)
- [ADR 0022: Alpha Graphics and Input Authority](adr/0022-alpha-graphics-input-authority.md)
- [ADR 0023: Alpha Boot Determinism and Entry State](adr/0023-alpha-boot-determinism-and-entry-state.md)
- [ADR 0024: Alpha Controller Helper Build Trust](adr/0024-alpha-controller-helper-build-trust.md)
- [ADR 0025: Alpha Pre-GUI Evidence Input and Continuity Sequencing](adr/0025-alpha-gui-continuity-evidence-sequencing.md)
- [ADR 0026: Alpha Platform Payload and State Sources](adr/0026-alpha-platform-payload-and-state-sources.md)
- [ADR 0027: Alpha Bootstrap Retirement and DMA Closure](adr/0027-alpha-bootstrap-retirement-and-dma-closure.md)
- [ADR 0028: Alpha Artifact and Service Identities](adr/0028-alpha-artifact-and-service-identities.md)
- [ADR 0029: Alpha State Ticket Lifecycle](adr/0029-alpha-state-ticket-lifecycle.md)
- [ADR 0031: Alpha Compact PCI BDF Encoding](adr/0031-alpha-compact-pci-bdf-encoding.md)
- [ADR 0032: Fast-Track Alpha Milestone Governance](adr/0032-fast-track-alpha.md)
- [ADR 0033: Bounded Usable Alpha Composition](adr/0033-usable-alpha-composition.md)
- [ADR 0034: Proposed Modern Alpha Update and Recovery Boundary](adr/0034-modern-alpha-update-and-recovery.md)
- [ADR 0035: Proposed Immutable IDE Inputs](adr/0035-immutable-ide-inputs.md)
- [ADR 0036: Proposed System-only Factory Repair](adr/0036-system-only-factory-repair.md)

- [ADR 0041: Expansion regression archive](adr/0041-expansion-regression-archive.md)

Gate 0 approval covers ADRs 0001–0016 and the Release 0 task packet. Later
indexed ADRs are authoritative only through their separately recorded approval
dates. No approval prevents ADR-governed evolution or makes an implementation
permanently irreplaceable.

## Sprint Alpha decision history and integration

- [Recorded Alpha owner choices](proposals/alpha-owner-choice-brief.md)
- [Historical proposal 0022](proposals/0022-alpha-graphics-input-authority.md)
- [Historical proposal 0023](proposals/0023-alpha-boot-determinism-and-entry-state.md)
- [Historical proposal 0024](proposals/0024-alpha-controller-helper-build-trust.md)
- [Historical proposal 0025](proposals/0025-alpha-gui-continuity-evidence-sequencing.md)
- [Historical proposal 0026](proposals/0026-alpha-platform-payload-and-state-sources.md)
- [Historical proposal 0027](proposals/0027-alpha-bootstrap-retirement-and-dma-closure.md)
- [Historical proposal 0028](proposals/0028-alpha-artifact-and-service-identities.md)
- [Historical proposal 0029](proposals/0029-alpha-state-ticket-lifecycle.md)
- [Historical boot follow-up choice brief](proposals/alpha-boot-followup-choice-brief.md)
- [Open proposal 0030: Alpha Accepted-Evidence Publication and Recovery](proposals/0030-alpha-accepted-evidence-publication-recovery.md)
- [Historical proposal 0031](proposals/0031-alpha-compact-pci-bdf-encoding.md)
- [Alpha Decision Integration Plan](proposals/alpha-decision-integration-plan.md)
- [Sprint Alpha Completion Evidence Map](tasks/sprint-alpha-completion-evidence-map.md)

- [Desktop implementation and limitations](desktop-implementation.md)
- [Desktop evidence publication guide](evidence/desktop-milestone-3.md)

- [Modern-v0 candidate System contract](interfaces/modern-system-v0.md)

- [Modern-v0 candidate lifecycle contract](interfaces/modern-lifecycle-v0.md)

## Active M5 implementation

- [Milestone 5 acceptance and delivery](tasks/fast-track-alpha-milestone-5.md)
- [Proposed Expansion composition (0037; no runtime authority)](proposals/0037-expansion-alpha.md)
- [Candidate network contract](interfaces/expansion-network-v0.md)
- [M5 measured progress](evidence/m5-progress.md)
